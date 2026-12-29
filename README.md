# NebulaOS *(v. 0.1.0)*

![Main Image](doc/images/0_1_0.png "Main Image") 

**NebulaOS** is an operating system written from scratch in Rust by NebulaJapanese-1221 (Based on ParvaOS by Francesco Giannice or gianndev). It is capable of running on all 64-bit x86 architecture computers with BIOS and has been found to run on QEMU as a virtual machine emulator.

## Features

- x86 CPU support (64 bit)
- VGA Text Mode
- Serial output
- CPU exceptions management
- Paging
- Heap allocation
- Basic shell
- Time management (PIT-based system)
- Driver ATA PIO Mode (Programmed Input/Output)
- Custom File System ([NebulaFS](doc/NebulaFS.md))
- Ability to save files on disk
- Graphical User Interface (GUI)

## Documentation

Documentation is available in [doc](doc/Commands.md)/ folder

## How to run NebulaOS?

To use NebulaOS you can just download the `NebulaOS.img` file from the release section in GitHub, and then use it on real hardware or just on a virtual machine (I've tested that on QEMU everything works).

If you don't want to just download the image file and you'd like to compile everything from scratch, see the section below...

## How to compile NebulaOS' code?

As I said you can just download the release image file of the operating system. But if otherwise you want to compile the whole project on your local machine, follow these instructions:

1. **Install Rust:**

   Rust is required to compile NebulaOS. You can download it from [rust-lang.org](https://www.rust-lang.org/).

2. **Clone the repo:**

    ```
    git clone https://github.com/gianndev/NebulaOS.git
    cd NebulaOS
    ```

3. **Install the needed crates**

    To build the image of the operating system there are some stuff you need to have installed. Just type the following command (it uses the makefile) for a complete setup
    ```
    make setup
    ```

4. **Compile the Rust code:**
    
    To build the image of the operating system you can use the Makefile just typing
    ```
    make image
    ```

5. **Run NebulaOS:**
    
    Once the image file is created, you can run it with QEMU typing in the terminal

    ```
    make run
    ```
    
    Make sure to have QEMU installed

## Version

The current latest version of NebulaOS is **0.1.0**

## Acknowledgments:
* A special thanks to Phil-Opp's [blog](https://os.phil-opp.com/) 
Francesco Giannice (ParvaOS developer)
## License

This project is licensed under the terms of the GNU General Public License v3.0 only (GPL-3.0-only).  
See the [LICENSE](./LICENSE) file for details.
