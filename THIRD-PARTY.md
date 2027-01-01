# 第三方许可证声明 / Third-Party Notices

`rcc 0.3.30` 自身的许可证为 `MIT OR Apache-2.0`（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）。
本文件只覆盖 `Cargo.lock` 里来自 crates.io 的第三方依赖，由 `scripts/third_party.py` 生成，请勿手工编辑。

## 生成方式

- 依据 `Cargo.lock` 固定住解析结果，逐包读取本机 Cargo registry 中该版本 `Cargo.toml` 的 `license` 字段（SPDX 表达式）。
- 本机未安装 `cargo-about` / `cargo-deny`，因此清单由上述字段确定性拼装：按 crate 名与版本排序，不含时间戳与本机路径，同一 `Cargo.lock` 重跑结果一致。
- 复现：先 `cargo fetch --locked`（把 `Cargo.lock` 中所有目标平台的 crate 取到 registry 缓存），再 `python scripts/third_party.py`。
- 本文件不内嵌各 crate 的完整许可正文与版权行；再分发前仍需 `cargo-about` 生成的全文或人工补齐，见文末待办。

## 汇总

- 第三方 crate 数量：196
- 许可证表达式种类：20
- 未确定许可证、需人工复核的 crate 数量：0

|许可证表达式|crate 数|
|---|---|
|`MIT OR Apache-2.0`|100|
|`MIT`|31|
|`Unicode-3.0`|18|
|`Apache-2.0 OR MIT`|12|
|`Unlicense OR MIT`|8|
|`Apache-2.0`|4|
|`MIT/Apache-2.0`|4|
|`Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`|3|
|`(MIT OR Apache-2.0) AND Unicode-3.0`|2|
|`Apache-2.0 OR ISC OR MIT`|2|
|`ISC`|2|
|`Unlicense/MIT`|2|
|`Apache-2.0 AND ISC`|1|
|`Apache-2.0 OR BSL-1.0`|1|
|`Apache-2.0/MIT`|1|
|`BSD-3-Clause`|1|
|`CDLA-Permissive-2.0`|1|
|`MIT OR Apache-2.0 OR LGPL-2.1-or-later`|1|
|`MIT OR Apache-2.0 OR Zlib`|1|
|`Zlib OR Apache-2.0 OR MIT`|1|

## 明细

|crate|版本|许可证|
|---|---|---|
|`aho-corasick`|`1.1.5`|`Unlicense OR MIT`|
|`atomic-waker`|`1.1.2`|`Apache-2.0 OR MIT`|
|`base64`|`0.22.1`|`MIT OR Apache-2.0`|
|`base64`|`0.23.1`|`MIT OR Apache-2.0`|
|`bitflags`|`2.13.3`|`MIT OR Apache-2.0`|
|`bstr`|`1.14.0`|`MIT OR Apache-2.0`|
|`bumpalo`|`3.20.4`|`MIT OR Apache-2.0`|
|`bytes`|`1.12.2`|`MIT`|
|`cc`|`1.16.0`|`MIT OR Apache-2.0`|
|`cfg-if`|`1.0.5`|`MIT OR Apache-2.0`|
|`cfg_aliases`|`0.2.2`|`MIT`|
|`chacha20`|`0.10.2`|`MIT OR Apache-2.0`|
|`convert_case`|`0.10.0`|`MIT`|
|`cpufeatures`|`0.3.2`|`MIT OR Apache-2.0`|
|`crossbeam-deque`|`0.8.8`|`MIT OR Apache-2.0`|
|`crossbeam-epoch`|`0.9.21`|`MIT OR Apache-2.0`|
|`crossbeam-utils`|`0.8.23`|`MIT OR Apache-2.0`|
|`crossterm`|`0.29.0`|`MIT`|
|`crossterm_winapi`|`0.9.1`|`MIT`|
|`derive_more`|`2.1.1`|`MIT`|
|`derive_more-impl`|`2.1.1`|`MIT`|
|`displaydoc`|`0.2.7`|`MIT OR Apache-2.0`|
|`document-features`|`0.2.12`|`MIT OR Apache-2.0`|
|`equivalent`|`1.0.3`|`Apache-2.0 OR MIT`|
|`errno`|`0.3.15`|`MIT OR Apache-2.0`|
|`fastrand`|`2.5.0`|`Apache-2.0 OR MIT`|
|`find-msvc-tools`|`0.1.18`|`MIT OR Apache-2.0`|
|`form_urlencoded`|`1.2.3`|`MIT OR Apache-2.0`|
|`futures`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-channel`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-core`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-executor`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-io`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-macro`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-sink`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-task`|`0.3.34`|`MIT OR Apache-2.0`|
|`futures-util`|`0.3.34`|`MIT OR Apache-2.0`|
|`getrandom`|`0.2.17`|`MIT OR Apache-2.0`|
|`getrandom`|`0.4.4`|`MIT OR Apache-2.0`|
|`globset`|`0.4.22`|`Unlicense OR MIT`|
|`hashbrown`|`0.17.2`|`MIT OR Apache-2.0`|
|`http`|`1.6.0`|`MIT OR Apache-2.0`|
|`http-body`|`1.1.0`|`MIT`|
|`http-body-util`|`0.1.5`|`MIT`|
|`httparse`|`1.10.1`|`MIT OR Apache-2.0`|
|`hyper`|`1.13.1`|`MIT`|
|`hyper-rustls`|`0.27.11`|`Apache-2.0 OR ISC OR MIT`|
|`hyper-util`|`0.1.23`|`MIT`|
|`icu_collections`|`2.4.0`|`Unicode-3.0`|
|`icu_locale_core`|`2.4.0`|`Unicode-3.0`|
|`icu_normalizer`|`2.4.0`|`Unicode-3.0`|
|`icu_normalizer_data`|`2.4.0`|`Unicode-3.0`|
|`icu_properties`|`2.4.0`|`Unicode-3.0`|
|`icu_properties_data`|`2.4.0`|`Unicode-3.0`|
|`icu_provider`|`2.4.0`|`Unicode-3.0`|
|`idna`|`1.1.0`|`MIT OR Apache-2.0`|
|`idna_adapter`|`1.2.2`|`Apache-2.0 OR MIT`|
|`ignore`|`0.4.35`|`Unlicense OR MIT`|
|`indexmap`|`2.15.0`|`Apache-2.0 OR MIT`|
|`ipnet`|`2.12.3`|`MIT OR Apache-2.0`|
|`itoa`|`1.0.19`|`MIT OR Apache-2.0`|
|`jiff`|`1.1.1`|`Unlicense OR MIT`|
|`jiff-core`|`1.1.1`|`Unlicense OR MIT`|
|`jiff-static`|`1.1.1`|`Unlicense OR MIT`|
|`js-sys`|`0.3.108`|`MIT OR Apache-2.0`|
|`libc`|`0.2.192`|`MIT OR Apache-2.0`|
|`linux-raw-sys`|`0.12.1`|`Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`|
|`litemap`|`0.8.3`|`Unicode-3.0`|
|`litrs`|`1.1.0`|`MIT OR Apache-2.0`|
|`lock_api`|`0.4.14`|`MIT OR Apache-2.0`|
|`log`|`0.4.35`|`MIT OR Apache-2.0`|
|`lru-slab`|`0.1.3`|`MIT OR Apache-2.0 OR Zlib`|
|`memchr`|`2.8.4`|`Unlicense OR MIT`|
|`mio`|`1.2.6`|`MIT`|
|`once_cell`|`1.21.4`|`MIT OR Apache-2.0`|
|`parking_lot`|`0.12.5`|`MIT OR Apache-2.0`|
|`parking_lot_core`|`0.9.12`|`MIT OR Apache-2.0`|
|`percent-encoding`|`2.3.2`|`MIT OR Apache-2.0`|
|`pin-project-lite`|`0.2.19`|`Apache-2.0 OR MIT`|
|`portable-atomic`|`1.15.0`|`Apache-2.0 OR MIT`|
|`portable-atomic-util`|`0.2.8`|`Apache-2.0 OR MIT`|
|`potential_utf`|`0.1.6`|`Unicode-3.0`|
|`proc-macro2`|`1.0.113`|`MIT OR Apache-2.0`|
|`quinn`|`0.11.12`|`MIT OR Apache-2.0`|
|`quinn-proto`|`0.11.19`|`MIT OR Apache-2.0`|
|`quinn-udp`|`0.5.16`|`MIT OR Apache-2.0`|
|`quote`|`1.0.47`|`MIT OR Apache-2.0`|
|`r-efi`|`7.2.0`|`MIT OR Apache-2.0 OR LGPL-2.1-or-later`|
|`rand`|`0.10.5`|`MIT OR Apache-2.0`|
|`rand_core`|`0.10.1`|`MIT OR Apache-2.0`|
|`rand_pcg`|`0.10.3`|`MIT OR Apache-2.0`|
|`redox_syscall`|`0.5.18`|`MIT`|
|`regex`|`1.13.2`|`MIT OR Apache-2.0`|
|`regex-automata`|`0.4.19`|`MIT OR Apache-2.0`|
|`regex-syntax`|`0.8.12`|`MIT OR Apache-2.0`|
|`reqwest`|`0.12.28`|`MIT OR Apache-2.0`|
|`ring`|`0.17.14`|`Apache-2.0 AND ISC`|
|`rmcp`|`3.17.1`|`Apache-2.0`|
|`rustc-hash`|`2.1.5`|`Apache-2.0 OR MIT`|
|`rustc_version`|`0.4.1`|`MIT OR Apache-2.0`|
|`rustix`|`1.1.7`|`Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`|
|`rustls`|`0.23.49`|`Apache-2.0 OR ISC OR MIT`|
|`rustls-pki-types`|`1.16.0`|`MIT OR Apache-2.0`|
|`rustls-webpki`|`0.103.17`|`ISC`|
|`rustversion`|`1.0.23`|`MIT OR Apache-2.0`|
|`ryu`|`1.0.23`|`Apache-2.0 OR BSL-1.0`|
|`same-file`|`1.0.6`|`Unlicense/MIT`|
|`scopeguard`|`1.2.0`|`MIT OR Apache-2.0`|
|`semver`|`1.0.28`|`MIT OR Apache-2.0`|
|`serde`|`1.0.230`|`MIT OR Apache-2.0`|
|`serde_core`|`1.0.230`|`MIT OR Apache-2.0`|
|`serde_derive`|`1.0.230`|`MIT OR Apache-2.0`|
|`serde_json`|`1.0.157`|`MIT OR Apache-2.0`|
|`serde_path_to_error`|`0.1.20`|`MIT OR Apache-2.0`|
|`serde_urlencoded`|`0.7.1`|`MIT/Apache-2.0`|
|`serde_yaml_ng`|`0.10.0`|`MIT`|
|`shlex`|`2.0.1`|`MIT OR Apache-2.0`|
|`signal-hook`|`0.3.18`|`Apache-2.0/MIT`|
|`signal-hook-mio`|`0.2.5`|`MIT OR Apache-2.0`|
|`signal-hook-registry`|`1.4.9`|`MIT OR Apache-2.0`|
|`similar`|`2.7.0`|`Apache-2.0`|
|`slab`|`0.4.12`|`MIT`|
|`smallvec`|`1.16.7`|`MIT OR Apache-2.0`|
|`socket2`|`0.6.7`|`MIT OR Apache-2.0`|
|`stable_deref_trait`|`1.2.1`|`MIT OR Apache-2.0`|
|`subtle`|`2.6.1`|`BSD-3-Clause`|
|`syn`|`2.0.119`|`MIT OR Apache-2.0`|
|`syn`|`3.0.12`|`MIT OR Apache-2.0`|
|`sync_wrapper`|`1.0.3`|`Apache-2.0`|
|`synstructure`|`0.14.0`|`MIT`|
|`tempfile`|`3.27.0`|`MIT OR Apache-2.0`|
|`thiserror`|`2.0.27`|`MIT OR Apache-2.0`|
|`thiserror-impl`|`2.0.27`|`MIT OR Apache-2.0`|
|`tinystr`|`0.8.5`|`Unicode-3.0`|
|`tinyvec`|`1.13.3`|`Zlib OR Apache-2.0 OR MIT`|
|`tokio`|`1.55.1`|`MIT`|
|`tokio-macros`|`2.7.2`|`MIT`|
|`tokio-rustls`|`0.26.6`|`MIT OR Apache-2.0`|
|`tokio-stream`|`0.1.19`|`MIT`|
|`tokio-util`|`0.7.20`|`MIT`|
|`tower`|`0.5.3`|`MIT`|
|`tower-http`|`0.6.11`|`MIT`|
|`tower-layer`|`0.3.3`|`MIT`|
|`tower-service`|`0.3.3`|`MIT`|
|`tracing`|`0.1.45`|`MIT`|
|`tracing-attributes`|`0.1.32`|`MIT`|
|`tracing-core`|`0.1.37`|`MIT`|
|`try-lock`|`0.2.5`|`MIT`|
|`unicode-general-category`|`1.1.0`|`Apache-2.0`|
|`unicode-ident`|`1.0.27`|`(MIT OR Apache-2.0) AND Unicode-3.0`|
|`unicode-normalization`|`0.1.26`|`(MIT OR Apache-2.0) AND Unicode-3.0`|
|`unicode-segmentation`|`1.14.0`|`MIT OR Apache-2.0`|
|`unicode-width`|`0.2.3`|`MIT OR Apache-2.0`|
|`unsafe-libyaml`|`0.2.11`|`MIT`|
|`untrusted`|`0.9.0`|`ISC`|
|`url`|`2.5.9`|`MIT OR Apache-2.0`|
|`utf8_iter`|`1.1.0`|`Apache-2.0 OR MIT`|
|`utf_types`|`1.0.0`|`Apache-2.0 OR MIT`|
|`walkdir`|`2.5.1`|`Unlicense/MIT`|
|`want`|`0.3.2`|`MIT`|
|`wasi`|`0.11.1+wasi-snapshot-preview1`|`Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`|
|`wasm-bindgen`|`0.2.131`|`MIT OR Apache-2.0`|
|`wasm-bindgen-futures`|`0.4.81`|`MIT OR Apache-2.0`|
|`wasm-bindgen-macro`|`0.2.131`|`MIT OR Apache-2.0`|
|`wasm-bindgen-macro-support`|`0.2.131`|`MIT OR Apache-2.0`|
|`wasm-bindgen-shared`|`0.2.131`|`MIT OR Apache-2.0`|
|`web-sys`|`0.3.108`|`MIT OR Apache-2.0`|
|`web-time`|`1.1.0`|`MIT OR Apache-2.0`|
|`webpki-roots`|`1.0.12`|`CDLA-Permissive-2.0`|
|`winapi`|`0.3.9`|`MIT/Apache-2.0`|
|`winapi-i686-pc-windows-gnu`|`0.4.0`|`MIT/Apache-2.0`|
|`winapi-util`|`0.1.11`|`Unlicense OR MIT`|
|`winapi-x86_64-pc-windows-gnu`|`0.4.0`|`MIT/Apache-2.0`|
|`windows-link`|`0.101.0`|`MIT OR Apache-2.0`|
|`windows-link`|`0.2.1`|`MIT OR Apache-2.0`|
|`windows-sys`|`0.52.0`|`MIT OR Apache-2.0`|
|`windows-sys`|`0.61.2`|`MIT OR Apache-2.0`|
|`windows-targets`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_aarch64_gnullvm`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_aarch64_msvc`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_i686_gnu`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_i686_gnullvm`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_i686_msvc`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_x86_64_gnu`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_x86_64_gnullvm`|`0.52.6`|`MIT OR Apache-2.0`|
|`windows_x86_64_msvc`|`0.52.6`|`MIT OR Apache-2.0`|
|`writeable`|`0.6.4`|`Unicode-3.0`|
|`yoke`|`0.8.4`|`Unicode-3.0`|
|`yoke-derive`|`0.8.4`|`Unicode-3.0`|
|`zerofrom`|`0.1.8`|`Unicode-3.0`|
|`zerofrom-derive`|`0.1.8`|`Unicode-3.0`|
|`zeroize`|`1.9.2`|`Apache-2.0 OR MIT`|
|`zerotrie`|`0.2.5`|`Unicode-3.0`|
|`zerovec`|`0.11.9`|`Unicode-3.0`|
|`zerovec-derive`|`0.11.7`|`Unicode-3.0`|
|`zmij`|`1.0.23`|`MIT`|

## 需人工复核

无：`Cargo.lock` 中全部第三方 crate 的许可证均已从 manifest 读到。

## 待办

- 完整许可正文与版权行尚未内嵌：需在有网络的环境安装 `cargo-about`（`cargo install cargo-about`）后按 `Cargo.lock` 生成全文，或按上表逐包人工补齐。
- 若后续新增依赖或升级版本，重跑 `scripts/third_party.py` 并复核「需人工复核」一节。
