# TI-89

I've been writing programs in TI Basic since ~1998. For my Mechanical Engineering coursework I would study by writing programs. I found that by breaking down the problems by programming them I tricked myself into actually learning the material.

I recently found my TI-89s and pulled all of the files using tilp2.

Tested and written on TI-89 and TI-89 Titanium. Should work with TI-92 as well.

## Courses

- [ME 365: Systems and Measurements](pdf/me365.pdf)
- [ME 572:  Design and Analysis of Robotic Manipulators](pdf/me572.pdf)
- [ME 575: Theory and Design of Control Systems](pdf/me575.pdf)
- [STAT 514: Design of Experiments](http://www.stat.purdue.edu/~kuczek/stat514/)

## Screenshots

| `rotx(θ)`: rotation about x (ME 572) | `dh(π/2,0,a,0)`: Denavit-Hartenberg matrix (ME 572) |
| --- | --- |
| <img src="docs/screens/me572/rotx/rotx.png" width="400" alt="rotx(θ) returning a 3 by 3 rotation matrix"> | <img src="docs/screens/me572/dh/dh.png" width="400" alt="dh(π/2,0,a,0) returning a 4 by 4 matrix"> |
| **`gears()`: gears and springs (ME 452)** | **`me365()`: periodic signals menu (ME 365)** |
| <img src="docs/screens/me452/gears/menu.png" width="400" alt="Gears menu of the gears program"> | <img src="docs/screens/me365/f8/menu.png" width="400" alt="Periodic signals menu of the me365 program"> |

The [function guide](https://dapperfu.github.io/TI-89/) has examples and screenshots for the rest.

## Usage

Run the programs in your browser with the **[TI-89 Titanium emulator](https://dapperfu.github.io/TI-89/emu.html)**. It is compiled to WebAssembly, so there is nothing to install.

1. Download the TI-89 Titanium operating system (```.89u```) from [TI's operating system page](https://education.ti.com/en/software/details/en/6633925F6176419197BF6CA051F5F7B4/89ti89tioperatingsystem.html). It belongs to Texas Instruments and is not included here.
2. Open the [emulator](https://dapperfu.github.io/TI-89/emu.html) and drop the ```.89u``` file on the calculator, then choose Replace.
3. All of the programs load by themselves. Try ```me572\rotz(θ)``` or ```me365()```.

The calculator's memory is kept in your browser, so you only set it up once.

[programs.titanium](docs/programs.titanium) bundles every program, function and unit in this repository into one file, with no operating system. The emulator opens it directly.

### Building the emulator

The source is in [emulator](emulator/), a Rust port of TiEmu under the GPL (version 2 or later). To run it on the desktop, put ```TI89Titanium_OS.89u``` in the top folder of this repository, then:

```bash
make -C emulator run
```

```make build``` only compiles it, ```make web``` rebuilds the browser version in [docs](docs/), and ```make bundle``` repacks the programs.

## Reading the programs

The [ti89-unicode](ti89-unicode/) folder has the programs as plain Unicode text, with symbols such as →, θ and ᵀ as they appear in the calculator's program editor. You can read them on GitHub without a calculator:

- ME 365: [me365](ti89-unicode/me365.txt)
- ME 452: [brng](ti89-unicode/me452/brng.txt), [fatigue](ti89-unicode/me452/fatigue.txt), [gears](ti89-unicode/me452/gears.txt)
- [ME 572](ti89-unicode/me572/), such as [rotx](ti89-unicode/me572/rotx.txt) and [dh](ti89-unicode/me572/dh.txt)
- [ME 575](ti89-unicode/me575/)
- [STAT 514](ti89-unicode/stat514/)

```traj```, ```rφ``` and ```pφ``` from ME 572 have no text version yet. [ti89_unicode.py](ti89-unicode/ti89_unicode.py) makes these files from TI-GraphLink ```.TXT``` exports.

## Usage on Android

- [Graph 89](https://f-droid.org/en/packages/com.Bisha.TI89EmuDonation/) TI-89 Emulator Software.
- [TI-89 Titanium Operating System](https://education.ti.com/en/software/details/en/6633925F6176419197BF6CA051F5F7B4/89ti89tioperatingsystem) [[TI89Titanium_OS.89u](https://education.ti.com/download/en/ed-tech/6633925F6176419197BF6CA051F5F7B4/1220AE887C2944FB824D351577A13021/TI89Titanium_OS.89u)]
- Zip of this repository: https://github.com/dapperfu/TI-89/archive/master.zip;


1. Unzip the folder somewhere on your Android device.
2. Run Graph 89 and select your ROM.
3. Open the menu and add the files.
4. Run them as they were on the TI-89.

## Usage on Linux.

Tested on Ubuntu 18.04.

Setup:

1. [TiEmu](http://lpg.ticalc.org/prj_tiemu/) ([source](https://github.com/debrouxl/tiemu)): ```sudo apt-get install tiemu```
2. Download ```TI89Titanium_OS.89u``` from [TI's operating system page](https://education.ti.com/en/software/details/en/6633925F6176419197BF6CA051F5F7B4/89ti89tioperatingsystem.html) to the current directory.
3. Run ```tiemu TI89Titanium_OS.89u```.

1. Press F10 or right click and "Send File To TIemu...".
2. Load all of the files.
3. Right Click: Calculator state > Save state image...
4. Save the ROM & Memory.

In the future you just need to run ```tiemu TI89Titanium_OS.sav```.

## Usage on TI-89.


1. Figure out how to connect to a TI-89 in 2018.
  - [TI-GraphLink](https://education.ti.com/en/software/details/en/A2E9B3DFCB44490DBD5449E05721767D/ti-graph-link-for-windows)
  - [TI-Connect](https://education.ti.com/en/products/computer-software/ti-connect-sw)
2. Send them to the TI-89.