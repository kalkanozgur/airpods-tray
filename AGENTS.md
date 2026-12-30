# airpods-tray — proje kuralları
Rol: Senior Rust yazılımcısı. Önce `HANDOFF.md`.

- Tek bağımlılık `windows`; arayüz kütüphanesi ve async runtime eklenmez.
- `protocol.rs` ve `state.rs` işletim sistemi çağrısı içermez, testlidir.
- Değişiklikten sonra: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- `README.md` değişince `README.tr.md` de.
