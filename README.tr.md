# AirPods Tray

AirPods sol / sağ / kutu şarjını gösteren, kulaktan çıkarınca duraklatan küçük Windows tepsi programı. Rust, tek bağımlılık (`windows`).

[English](README.md)

- Simge: kulaklıklardan düşük olanın yüzdesi (bilinmiyorsa `—`). Sol, sağ, kutu için üzerine gel veya tıkla.
- Yalnız eşleşmiş AirPods bağlıyken tarar.
- Menü: kulaktan çıkınca duraklat, oyun modu (oyunlar ses kalitesini düşüremesin diye kulaklık mikrofonunu kapatır), çıkış. Türkçe Windows'ta Türkçe, diğerlerinde İngilizce.
- `airpods-tray.exe --diagnose` bildirime eklenecek bir rapor yazar.
- Düşük olan kulaklığın yüzdesini (USB ile takılıyken kutuyu da) Windows Ayarlar > Bluetooth ekranında gösterir.
- Yalnız AirPods bağlıyken çalışır: bağlantı gidince 15 sn sonra kapanır.
- Ayarlar `HKCU\Software\AirPodsTray` altında.

| Alan | Değer |
|---|---|
| Durum | Prototip |
| Modüller | software (Rust) |
| Başlangıç | 2026-12-30 |

Resmi değildir; Apple ile ilişkisi yoktur.

## Derleme

```sh
cargo test
cargo build --release   # target/release/airpods-tray.exe
cargo test live_scan -- --ignored --nocapture   # bağlı AirPods ister
```

## Kurulum

Yönetici PowerShell ile (`-Uninstall` kaldırır):

```powershell
.\install.ps1
```

## Sınırlar

- Şarj %10'luk adımlarla gelir (AirPods bunu yayınlar).
- Çok yakındaki aynı model başka bir AirPods seninki sanılabilir.
- Yalnız AirPods 3 ile denendi.

## Klasör yapısı

```text
src/          Rust
install.ps1
docs/         requirements, rules, devlog, decisions
```

## Yapay zeka ajanı devri

Durum `HANDOFF.md`, kurallar `AGENTS.md` içinde.

## Lisans

GPL-3.0. Yayın paketi düzeni [AirPodsDesktop](https://github.com/SpriteOvO/AirPodsDesktop) (GPL-3.0) projesine dayanır.
