# HANDOFF — AirPods Tray
**Güncelleme:** 2026-12-30 · **Güncelleyen:** Claude Code

## Durum
Çalışıyor ve kurulu (görev modu: yalnız AirPods bağlıyken). Public depo, CI var.

## Açık sorun / blokaj
- Bağlantının ilk ~8 sn'sinde play'e basılırsa ses hoparlörden gelir (kullanıcı kararı: düzeltilmeyecek; kod `git log` "resident test mode" içinde).

## Açık sorular
- (yok)

## Yapılacaklar
- (yok)

## Sıradaki adımlar (sırayla)
1. Elle test: simge, duraklatma, uyku dönüşü, yeniden bağlanma (tüketim iyileştirmesinden sonra).
2. Genel kullanım: diğer modeller, tüm kutu kimlikleri, TR/EN arayüz, yetkisiz kurulum seçeneği, hazır exe sürümü.
3. v0.1.0-dev.2 veya v0.1.0 sürümü.

## Dokunma
- `protocol.rs` bayt düzeni gerçek paketle doğrulanmadan değiştirilmez.

## Kritik dosyalar
- `AGENTS.md`, `docs/requirements.md`

## Doğrulama
- `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build --release`
