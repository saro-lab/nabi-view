# zip 9.9.0 for Nabi View on Apple platforms

Source: https://crates.io/api/v1/crates/zip/9.9.0/download
SHA-256 of the published crate: `07db37dec4a7c468df4723fba4cadb4822d1d0f10dbea367100b6a6881b2a9c9`.
Upstream repository: https://github.com/zip-rs/zip2
License: MIT (see LICENSE).

Nabi View uses this copy only for macOS and iOS. The package is named
`zip-apple`; its library API still uses the upstream `zip` name. The local
`zipcrypto` feature gates the upstream legacy ZIP cipher module and its
reader/writer branches. The application enables neither `zipcrypto` nor
`aes-crypto`. The plain ZIP codecs remain the same. All other platforms
use the original registry package.
