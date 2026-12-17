# Supported systems

The PipeWire version Riff needs depends on how you play music:

- Soloist needs PipeWire 0.3.72 or later as the system's sound server.
- Librespot needs PipeWire 0.3.18 or later as the system's sound server. It also
  works with PulseAudio, whichever version of PipeWire is installed.

Installing from source also needs GTK 4.22, libadwaita 1.9 and GLib 2.88 or later
from the system's own packages.

| Operating system     | PipeWire | GTK    | libadwaita | GLib   | Flatpak with Soloist | Flatpak with Librespot | Install from source                           |
|----------------------|----------|--------|------------|--------|----------------------|------------------------|-----------------------------------------------|
| Fedora 45            | 1.6.12   | 4.24.2 | 1.10.0     | 2.90.1 | ✅                   | ✅                     | ✅                                            |
| Fedora 44            | 1.6.12   | 4.22.5 | 1.9.4      | 2.88.4 | ✅                   | ✅                     | ✅                                            |
| Fedora 43            | 1.4.11   | 4.20.4 | 1.8.8      | 2.86.5 | ✅                   | ✅                     | ❌ GTK, libadwaita and GLib too old           |
| Ubuntu 26.04 LTS     | 1.6.2    | 4.22.4 | 1.9.1      | 2.88.0 | ✅                   | ✅                     | ✅                                            |
| Ubuntu 24.04 LTS     | 1.0.5    | 4.14.5 | 1.5.0      | 2.80.0 | ✅                   | ✅                     | ❌ GTK, libadwaita and GLib too old           |
| Ubuntu 22.04 LTS     | 0.3.48   | 4.6.9  | 1.1.7      | 2.72.4 | ❌ PipeWire too old  | ✅                     | ❌ PipeWire, GTK, libadwaita and GLib too old |
| Linux Mint 23        | 1.6.2    | 4.22.4 | 1.9.1      | 2.88.0 | ✅                   | ✅                     | ✅                                            |
| Linux Mint 22        | 1.0.5    | 4.14.5 | 1.5.0      | 2.80.0 | ✅                   | ✅                     | ❌ GTK, libadwaita and GLib too old           |
| Linux Mint 21        | 0.3.48   | 4.6.9  | 1.1.7      | 2.72.4 | ❌ PipeWire too old  | ✅                     | ❌ PipeWire, GTK, libadwaita and GLib too old |
| Debian 13 "Trixie"   | 1.4.2    | 4.18.6 | 1.7.6      | 2.84.4 | ✅                   | ✅                     | ❌ GTK, libadwaita and GLib too old           |
| Debian 12 "Bookworm" | 0.3.65   | 4.8.3  | 1.2.2      | 2.74.6 | ❌ PipeWire too old  | ✅                     | ❌ PipeWire, GTK, libadwaita and GLib too old |
| openSUSE Leap 16     | 1.6.8    | 4.18.6 | 1.7.5      | 2.84.4 | ✅                   | ✅                     | ❌ GTK, libadwaita and GLib too old           |
