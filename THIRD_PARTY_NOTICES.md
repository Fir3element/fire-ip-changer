# Third-party notices

Fire IP Changer uses the following third-party components.

## Qt

The Qt Toolkit is Copyright (C) The Qt Company Ltd. and other contributors. Fire IP Changer uses Qt under the
terms of the GNU Lesser General Public License version 3 (LGPL-3.0), linked dynamically: the Qt libraries are
separate DLLs that can be replaced. The license texts are in [LICENSES/LGPL-3.0.txt](LICENSES/LGPL-3.0.txt) and
[LICENSES/GPL-3.0.txt](LICENSES/GPL-3.0.txt). Each release zip also has `LICENSES/QT.txt`, which names the
exact Qt version it ships and links to that version's source code and to the licenses of the third-party
components inside Qt.

## Rust crates

The Rust crates compiled into the executable (cxx, serde, toml and their dependencies) are under the MIT or
Apache-2.0 licenses. `scripts/package.ps1` generates their notices with
[cargo-about](https://github.com/EmbarkStudios/cargo-about) into `LICENSES/RUST-CRATES.txt` in each release zip.

## Microsoft C++ runtime

Release zips include the Microsoft Visual C++ runtime DLLs next to the executable, as redistributable files of
Visual Studio.

## Fluent UI System Icons

Used for the star, settings and status icons in `app/resources/icons/`.
Source: <https://github.com/microsoft/fluentui-system-icons>.

```
MIT License

Copyright (c) 2020 Microsoft Corporation

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Fluent Emoji

The application icon is based on the "Fire" emoji.
Source: <https://github.com/microsoft/fluentui-emoji>.

```
    MIT License

    Copyright (c) Microsoft Corporation.

    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:

    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE
```
