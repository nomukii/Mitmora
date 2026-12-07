# Third-Party Notices

Mitmora is released under the MIT License (see `LICENSE`). It ports behaviour from, and reuses
code of, the projects below. Their copyright notices and license texts are reproduced here as
required by their licenses.

Third-party Rust crates and npm packages pulled in as dependencies keep their own license files;
`cargo deny check licenses` enforces the allowed set (see `deny.toml`).

## mitmproxy

- Project: https://github.com/mitmproxy/mitmproxy
- Used for: reference behaviour (proxy layers, TLS decisions, options, filter syntax, file formats),
  ported to Rust. Baseline version 12.2.x.
- License: MIT

```
Copyright (c) 2013, Aldo Cortesi. All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## mitmproxy_rs

- Project: https://github.com/mitmproxy/mitmproxy_rs
- Used for: WireGuard, local process capture and user-space network stack, as a Git dependency of
  `mitmora-capture` (from milestone M7). Baseline version 0.12.x.
- License: MIT

```
Copyright (c) 2022, Fabio Valentini and Maximilian Hils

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

## WinDivert (planned, milestone M7)

Local process capture will ship the WinDivert driver as separate files, which are dual-licensed
under LGPL-3.0 or GPL-2.0. Its notice and license text will be added here together with the
feature.
