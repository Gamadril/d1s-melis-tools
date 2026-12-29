# Allwinner F133/D1s Melis Firmware Toolkit

Custom tools to parse, extract, modify, and repack firmware for Allwinner F133/D1s (RISC-V) devices running Melis RTOS.

**Primary designed for:** Aftermarket automotive infotainment devices with CarPlay and Android Auto support, and similar consumer electronics based on the F133/D1s SoC running Melis RTOS.

**Note:** This toolkit should works with any F133/D1s Melis RTOS device - if not, create an issue and provide the dump/image.
Device-specific reverse engineering notes and examples are documented separately.

The same tree also contains two tools for the device's **Bluetrum AB5301B companion MCU**: `mcu_tool` decodes `LTTMcu.bin` updates and raw flash dumps, and `mcu_dump` reads the MCU's internal flash over UART when no update file exists.
Their format and decoding are separate from the Allwinner firmware.
See [docs/AB5301B.md](docs/AB5301B.md) for commands, options and output files, and [docs/CRWN_DUMP_PROTOCOL.md](docs/CRWN_DUMP_PROTOCOL.md) for the UART bootloader protocol.

`mcu_dump` is based on the kagaimiq's excellent [bluetrum-tools](https://github.com/kagaimiq/bluetrum-tools) — and was the starting point for this tool.
The CRWN (AB53xx) part needed its own RAM stub, since the AB560x blob does not run on it.

Get the latest Release Build for your platform to start.

**Platform Notes:** Developed and tested primarily on Linux (Kubuntu).
Windows and macOS support is included via helper scripts but less extensively tested.

> [!NOTE]
> If you land here because you just want to change the start image of your device - check `Quick Start: Change Startup Logo` in [docs/INFO.md](docs/INFO.md).

## Tools

Day-to-day binaries: **`dump_tool`** (firmware), **`img_tool`** (Allwinner `IMAGEWTY` `.img` firmware update images), **`data_renderer`** (`.data` UI), and **`compile_fex`** (recompile an edited `sys_config.fex`).
To get a dump in the first place there is `xfel_spi_nor` (over USB in FEL mode) and the [SD card NOR dumper](#sd-card-nor-dumper-nor_dumper), bootable SD card images that dump the NOR onto the same card - no FEL mode, PC connection.

`melis-boot`, `minfs`, `gpt`, `udisk`, `image`, `dump`, and `melis-data` are internal libraries — not standalone tools themselves, though `melis-boot` is where `compile_fex` lives as a binary target, and `image` is what `img_tool` is built on.

You can use the compiled executables directly...
```bash
# Unpack full SPI NOR dump → boot0, GPT partitions, MinFS, UDISK, bootA (epos.img + sys_config.fex)
./dump_tool extract dump.bin out_dir

# Repack after editing the extracted tree (ROOTFS, UDISK, bootA, …).
# Edited bootA/epos.img is recompressed when it differs from
# melis-lzma.decompressed. Recompile edited sys_config.fex into
# melis-config.bin first (see docs/INFO.md).
./dump_tool pack out_dir dump.repacked.bin
```

```bash
# Extract an Allwinner IMAGEWTY (.img) firmware update image → items + image.cfg
# plus nested bootA (TOC1) and ROOTFS (MinFS) into <item>.out/ (same idea as dump_tool)
./img_tool extract firmware.img out_dir

# Repack a previously extracted (and optionally edited) directory back to .img
# Nested <item>.out/ trees are packed first; V*.fex verify checksums are refreshed.
# Output defaults to LTTF133.img (HZ-B500 SD/USB name).
./img_tool pack out_dir [LTTF133.img]

# Build a .img from a dump_tool extract tree (boot0 + GPT + bootA + ROOTFS)
./img_tool from-dump dump_out_dir [LTTF133.img]
```

... or included helper scripts
```bash
./extract_dump.sh nor_dump.bin          # Linux / macOS
./pack_dump.sh [nor_repacked.bin]
```

```powershell
.\extract_dump.ps1 nor_dump.bin           # Windows
.\pack_dump.ps1 [nor_repacked.bin]
```

**Unpack layout** (under `out_dir/`):

```text
boot0.bin                   # eGON SPL, first stage (~49 KiB at SPI NOR offset 0)
gpt.bin.out/
  0_ppt.bin                 # GPT preamble (LBA 0–1): protective MBR + primary GPT header — not a data partition
  1_bootA.bin               # raw GPT partition image
  1_bootA.bin.out/          # TOC1 boot package
    epos.img                # OpenSBI + Melis kernel; edited version is repacked
    melis-config.bin
    sys_config.fex          # decompiled hardware config
    pin_mappings.md         # created sumary just for info
    melis-lzma.bin
    melis-lzma.decompressed # original decompressed kernel for comparison
  2_ROOTFS.bin              # raw GPT partition image
  2_ROOTFS.bin.out/         # MinFS (apps/, mod/, res/)
  3_UDISK.bin               # raw GPT partition image
  3_UDISK.bin.out/          # FAT16 user disk
```

`0_ppt.bin` is extracted for inspection only.
`dump_tool pack` keeps the original `gpt.bin` header region and does not read `0_ppt.bin`.
See [docs/INFO.md](docs/INFO.md) for layout details.

**`img_tool extract`** writes the flat IMAGEWTY items plus `image.cfg`.
Any item that is TOC1 (`bootA`) or MinFS (`ROOTFS`) is also unpacked.

**`img_tool from-dump`** takes a dump extract (`boot0.bin` + `gpt.bin`), splices edited ROOTFS/UDISK/bootA like `dump_tool pack`, then wraps them as 'IMAGEWTY' image.

## Boot Chain

1. **boot0.bin** (~49 KiB, SPI NOR) — first stage
2. **GPT** — `1_bootA`, `2_ROOTFS` (MinFS), `3_UDISK` (FAT16)
3. **bootA** — TOC1 / `sunxi-package`: `melis-lzma` + `melis-config`
4. Kernel loads **epos.img**, mounts **D:** ROOTFS, **E:** UDISK, **F:** SDCARD, starts desktop

Sub-crate roles:

| Crate        | Role                                                |
|--------------|-----------------------------------------------------|
| `dump`       | Raw NOR dump header                                 |
| `gpt`        | Partition extract/splice                            |
| `melis-boot` | bootA TOC1 pack/unpack, LZMA extract, `sys_config` decompile/compile (also home of the `compile_fex` binary) |
| `minfs`      | ROOTFS pack/unpack                                  |
| `udisk`      | UDISK FAT16 pack/unpack                             |
| `image`      | Allwinner `IMAGEWTY` `.img` pack/unpack — backs the `img_tool` binary |

## SD Card NOR Dumper (`nor_dumper`)

Bootable SD card images that back up the 16 MiB SPI NOR (stock firmware) without FEL, a PC connection or Linux.
Boot0 and OpenSBI start U-Boot, which runs the script `nordump.scr` from the card's FAT partition, reads the whole flash and saves it on the same card.
Nothing is ever written to the flash.

| Image | Use |
|---|---|
| [`nor_dumper_backlight.img.xz`](nor_dumper/nor_dumper_backlight.img.xz) | HZ-B500: the backlight (PG15, PD22) turns on at the start and off when finished (success or failure) |
| [`nor_dumper.img.xz`](nor_dumper/nor_dumper.img.xz) | Other F133/D1s boards with unknown wiring: touches no GPIO and shows no progress; wait about a minute or two|

1. Write the image to an SD card (whole device, erases the card).
   The card gets a 40 MiB FAT16 partition labelled `NORDUMP`.

   ```bash
   xz -dc nor_dumper/nor_dumper_backlight.img.xz | sudo dd of=/dev/sdX bs=1M conv=fsync
   ```

   balenaEtcher should take the `.img.xz` directly.
2. Insert the card into the device and power it on.
   The SD card has priority over the NOR, so nothing else needs to be done.
3. When the backlight goes off, disconnect the power.
4. On a PC, copy `nordump.bin` (the flash) and `nordump.log` from the `NORDUMP` partition.
   `dump_tool` and `img_tool` read the dump.

`nordump.log` contains `result=ok` with `size` and `sha256` of the dump, or `result=failed` with an `error` (no or unknown flash, read error, partition full).
Progress and errors also go to UART0 (PE2 TX / PE3 RX, 115200 8N1).

Limits: flash up to 32 MiB, and the flash chip must be known to U-Boot (an unknown chip shows its JEDEC ID on UART0).
Boot0 carries the HZ-B500 DRAM settings and U-Boot its device tree (SD card on SDC0, flash on SPI0: PC2 clk, PC3 cs, PC4 mosi, PC5 miso); a board that differs stops early or reports no flash.

The images contain Boot0 (GPL-2.0+), OpenSBI (BSD-2-Clause) and U-Boot (GPL-2.0+, mainline with an F133/D1s target added) and are built from [hz-b500-buildroot](https://github.com/Gamadril/hz-b500-buildroot) (see its "Dumping the SPI NOR" section):

```bash
make BR2_EXTERNAL=../hz-b500-buildroot O=output-nordumper hz_b500_nordumper_defconfig && make O=output-nordumper
```

## Release Bundle

Each archive's `bin/` directory contains `dump_tool`, `img_tool`, `mcu_tool`, `mcu_dump`, `data_renderer`, `compile_fex`, and `xfel_spi_nor`.

| Platform | Archive |
|----------|---------|
| Linux x86_64 | `melis-tools-linux-x86_64.tar.gz` |
| macOS (Apple Silicon) | `melis-tools-macos-aarch64.tar.gz` |
| Windows x86_64 | `melis-tools-windows-x86_64.zip` |

## Documentation

See the following documentation files for detailed technical information:

* [docs/INFO.md](docs/INFO.md) — Boot process, partition layout, reverse engineering, SD/USB `.img` update, `.data` UI format, device-specific
* [docs/PIN_MAPPING.md](docs/PIN_MAPPING.md) — F133 GPIO / mux reference
* [docs/AB5301B.md](docs/AB5301B.md) — Companion MCU: `LTTMcu.bin` extraction, decoding, and dumping its internal flash
* [docs/CRWN_DUMP_PROTOCOL.md](docs/CRWN_DUMP_PROTOCOL.md) — AB5301B UART bootloader protocol (what `mcu_dump` implements)

## `.data` UI tools

```bash
./data_renderer path/to/Main.data
./data_renderer --lang en path/to/Main.data
```

Opens a window for one `.data` and prints the widget/resource tree on stdout.
Quick viewer: 1:1 surface blit, not a pixel-accurate device compositor.
`--lang` picks a column from `apps/Language` when that directory sits next to `Data/`.

See [docs/INFO.md](docs/INFO.md) §7 for the `.data` format.
