# AirPods Tray — proje kuralları
AirPods pil durumunu Windows'ta gösteren küçük Rust programı.

Rol: Senior Rust yazılımcısı.

## Önce oku
1. `HANDOFF.md` — son durum, sıradaki adımlar, "Dokunma" listesi
2. `docs/rules/common.md` — ortak kurallar (aynıları global `CLAUDE.md`'nde olan Claude Code atlar)
3. Dokunacağın modülün kuralı (aşağıda)

## Modül kuralları
@docs/rules/rust.md

## Proje özel
- Kod kökteki `src/` altında (Cargo düzeni); tek bağımlılık `windows`, arayüz kütüphanesi ve async runtime eklenmez.
- `protocol.rs` ve `state.rs` işletim sistemi çağrısı içermez, testlidir.
- Public depo: aygıt adresi, seri no, kişisel yol commit'lenmez.

## Değişirse ne etkilenir
| Değişen | Birlikte güncelle |
|---|---|
| `README.md` | `README.tr.md` |
| Kurulum davranışı (`install.ps1`) | İki README, `docs/requirements.md` |

## Oturum sonu
`HANDOFF.md`'yi güncelle, devlog'a ekle. Eksik bilgiyi varsayma, sor.
