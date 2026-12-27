![KaleOS](assets/intro/banner.webp)

# KaleOS

**Raspberry Pi 4 için Rust ile sıfırdan yazılmış, yetki tabanlı bir mikroçekirdek işletim sistemi.**

[![CI](https://github.com/mekserina/KALEOS-Showcase/actions/workflows/ci.yml/badge.svg)](https://github.com/mekserina/KALEOS-Showcase/actions/workflows/ci.yml)

[English](README.md) · [Açık kodlar](#açık-kodlar) · [Donanım kanıtları](evidence/SUMMARY.md) · [Doğrulama durumu](VERIFICATION.md) · [Bilinen sınırlar](#bilinen-sınırlar)

KaleOS, altında Linux olmadan doğrudan Raspberry Pi 4 üzerinde açılır. Çekirdek görev sırasını, belleği, yetkileri ve süreçler arası iletileri yönetir. Depolama, ağ, ses, grafik ve masaüstü ayrı kullanıcı süreçleri olarak çalışır. Bir süreç donanıma ancak imzalı bir yetkiyle ulaşır; [yayımlanan UART günlüğünde](evidence/rpi4_bcm2711_avionics_hil.log) çekirdeğin yetkisiz istekleri geri çevirdiği görülür.

![Şafak masaüstü](assets/intro/desktop.webp)

*Şafak, KaleOS'un masaüstü. Açılış görseli dışında bu sayfadaki resimler, gerçek bir Raspberry Pi 4'ün ekran kaydından alınmış karelerdir; bazıları büyütülmüştür.*

## Nasıl Kurulu

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/intro/architecture_tr_dark.svg">
  <img alt="KaleOS mimarisi: uygulamalar ve servisler kullanıcı alanında çalışır, çekirdeğe sistem çağrılarıyla ulaşır" src="assets/intro/architecture_tr_light.svg">
</picture>

## Bugün Neler Yapıyor

- **Sürücüler çekirdeğin dışında.** Wi-Fi, Bluetooth, ses, V3D grafik işlemcisi, kamera, donanımla video çözme ve SD kart sürücüsüyle birlikte depolama servisi kullanıcı alanında (EL0) çalışır. USB ve temel platform sürücüleri hâlâ çekirdektedir; çekirdek SD kart sürücüsünün kendi kopyasını da taşır.
- **Bellek koruması.** Yazılabilen sayfa çalıştırılamaz, `fork` belleği yazılana kadar paylaşır, Linux programları her seferinde rastgele adreslere yüklenir.
- **WebAssembly yalıtımı.** Modüller çalışmadan önce denetlenir ve yalnız izin verilen çağrıları yapar. Sınır dışına erişim modülü durdurur, sistemi değil.
- **Linux programları.** Bash, Python 3 ve Node.js'in AArch64 sürümleri, yerel süreçlerden ayrı bir uyumluluk katmanında çalışır.
- **Ağ.** Yerleşik TLS istemcisi sunucunun sertifika zincirini, adını ve geçerlilik tarihlerini denetler; biri tutmazsa bağlantıyı keser.
- **Eksiksiz bir masaüstü.** Pencere yöneticisi, dosya yöneticisi, tarayıcı, terminal, kod düzenleyici, Paint, hesap makinesi, müzik ve video oynatıcı, bir de uygulamanın istediği izinleri gösteren kurucu.

| | |
|:---:|:---:|
| ![Uygulama menüsü](assets/intro/launcher.webp)<br>Uygulama menüsü | ![Koyu tema ve ayarlar](assets/intro/dark_theme.webp)<br>Ayarlar, koyu tema |
| ![Not Defteri](assets/intro/notepad.webp)<br>Not Defteri, yerleşik KaleScript dilini çalıştırırken | ![Hesap makinesi](assets/intro/calculator.webp)<br>Hesap makinesi: bir fonksiyon ve türevi |
| ![3B Stüdyo](assets/intro/studio_3d.webp)<br>3B Stüdyo; çizimi VideoCore VI yapıyor | ![Paint](assets/intro/paint.webp)<br>Paint'te üç boyutlu sahne |
| ![Güvenlik testi](assets/intro/wasm_trap.webp)<br>64 KiB belleği olan modül 4 MiB adresini okumak istiyor ve durduruluyor | ![Terminal](assets/intro/terminal.webp)<br>Terminalde Python 3 ve Node.js |

## Açık Kodlar

- **Açık kodlar (`Apache-2.0 OR MIT`):** Çekirdek ve servisler şimdilik kapalı kaynak. Bu depoda projeden çıkarılmış, kendi başına derlenen **üç** `#![no_std]` crate var; üçünün de dış bağımlılıkları ve `unsafe` blokları yok (`Rust 1.78+` MSRV, toplam `111` test ve `26` Kani sınaması):

| Kod | Ne işe yarar | Test | Kani |
|---|---|---:|---:|
| [`kaleos-ccsds`](crates/kaleos-ccsds) | Uzay araçlarıyla haberleşme paketleri (CCSDS 133.0-B-1 ve ECSS PUS-C) | 61 | 14 |
| [`kaleos-cap-model`](crates/kaleos-cap-model) | KaleOS yetki belirteçleri, SipHash-2-4 ve CDT iptal modeli | 36 | 6 |
| [`kaleos-wcet`](crates/kaleos-wcet) | Sabit bellekli 16-kovalı WCET histogramı, top-128 kuyruk ve tamsayı `cycles_to_ns` | 14 | 6 |

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo check --workspace --target aarch64-unknown-none
cargo kani --workspace
cargo run -p kaleos-ccsds --example ping
cargo run -p kaleos-cap-model --example revoke
cargo run -p kaleos-wcet --example histogram
```

Testler ve Kani kanıtları her değişiklikte CI'da çalışır. Masaüstüsüz `avionics` profiline ait fiziksel Raspberry Pi 4 (BCM2711) ölçümleri [kanıt özetinde](evidence/SUMMARY.md) yer alır:
- **3 dk 4-istemcili FlatSat UDP dayanıklılık (soak) testi:** `1,390,837 / 1,390,837` paket OK (`0` kayıp, `7,720.6 pps`), RTT `p50=467 us` / `p99=931 us`, **Boş RAM `6,747,468 KB → 6,747,468 KB` (`0 KB` fark)**, `PANIC=0`.
- **Yük altında 100k Core 3 IPC WCET:** `7,720.6 pps` yük altında `p50=2,264–2,265 cyc (1,509–1,510 ns)`, `p95=2,394 cyc`, `p99=2,532–2,535 cyc`, `errors=0`.
- **Otonom hata kurtarma:** `kill 32` → `10 ms` (`PID 33` + `10,000/10,000` HIL + eski UDP `4010` temizliği); opt-in `fault-inject-test` ile gerçek donanımsal EL0 `DataAbort` (`STR XZR, [0x40]`) → `PANIC=0`, `92 ms` otonom kurtarma.

## Bilinen Sınırlar

- Yalnız tek bir Raspberry Pi 4 Model B (BCM2711) üzerinde denendi.
- Çekirdeğin bütünü biçimsel olarak doğrulanmış değildir (`Kani` sınırlı model denetimidir; seL4 Isabelle/HOL tam çekirdek ispatına eşdeğer değildir).
- Bağımsız bir güvenlik denetiminden geçmedi; havacılık veya güvenlik sertifikası yok.
- `3 dk` soak testi 4 eşzamanlı istek-yanıt UDP istemcisi (`7,720.6 pps`) ile yapıldı; tam `1 Gbps` hat hızı DMA patlama testi ve çok saatlik termal test yapılmadı.
- Hibrit EL1/EL0 yapısı: temel platform sürücüleri (MMU, GIC, zamanlayıcı, PL011, watchdog, EMMC2/virtio-blk) hâlâ EL1'dedir.

## Lisans ve Yazar

`crates/` altındaki kodlar [Apache 2.0](LICENSE-APACHE) ya da [MIT](LICENSE-MIT) ile kullanılabilir. Diğer belgeler ve görseller: © 2026 Mekserina Karaosmanoğlu.

KaleOS'u **Mekserina Karaosmanoğlu** ([@mekserina](https://github.com/mekserina)) tasarlıyor ve geliştiriyor.
