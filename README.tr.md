# AirPods Tray

AirPods sol / sağ / kutu şarjını gösteren, kulaktan çıkarınca duraklatan küçük Windows tepsi programı. Rust, tek bağımlılık (`windows`).

[English](README.md)

- Simge: kulaklıklardan düşük olanın yüzdesi (bilinmiyorsa `—`). Sol, sağ, kutu için üzerine gel veya tıkla.
- Yalnız eşleşmiş AirPods bağlıyken tarar.
- Menü: kulaktan çıkınca duraklat, Windows ile başlat, çıkış.
- Ayarlar `HKCU\Software\AirPodsTray` altında.

## Derleme

```sh
cargo test
cargo build --release   # target/release/airpods-tray.exe
cargo test live_scan -- --ignored --nocapture   # bağlı AirPods ister
```

## Sınırlar

- Şarj %10'luk adımlarla gelir (AirPods bunu yayınlar).
- Çok yakındaki aynı model başka bir AirPods seninki sanılabilir.
- Yalnız AirPods 3 ile denendi.

## Lisans

GPL-3.0. Yayın paketi düzeni [AirPodsDesktop](https://github.com/SpriteOvO/AirPodsDesktop) (GPL-3.0) projesine dayanır.
