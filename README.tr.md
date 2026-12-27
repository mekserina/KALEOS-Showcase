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

Çekirdek ve servisler şimdilik kapalı kaynak. Bu depoda projeden çıkarılmış, kendi başına derlenen iki kod var. İkisi de `no_std`; dış bağımlılıkları ve `unsafe` blokları yok.

| Kod | Ne işe yarar | Test | Kani |
|---|---|---:|---:|
| [`kaleos-ccsds`](crates/kaleos-ccsds) | Uzay araçlarıyla haberleşme paketleri (CCSDS ve ECSS PUS-C'nin bir bölümü) | 61 | 14 |
| [`kaleos-cap-model`](crates/kaleos-cap-model) | KaleOS yetkilerinin küçük, okunabilir bir modeli | 36 | 6 |

```bash
cargo test --workspace
cargo run -p kaleos-ccsds --example ping
cargo run -p kaleos-cap-model --example revoke
```

Testler ve Kani kanıtları her değişiklikte CI'da çalışır. Ölçümler masaüstüsüz `avionics` derlemesine aittir ve [kanıt özetinde](evidence/SUMMARY.md) anlatılır.

## Bilinen Sınırlar

- Yalnız Raspberry Pi 4 Model B üzerinde denendi.
- Çekirdeğin bütünü biçimsel olarak doğrulanmış değildir. Neyin doğrulandığı, neyin doğrulanmadığı [doğrulama sayfasında](VERIFICATION.md) yazar.
- Bağımsız bir güvenlik denetiminden geçmedi; hiçbir havacılık ya da güvenlik sertifikası yok.
- Yayımlanan gecikme değerleri ölçümdür, kanıtlanmış üst sınır değildir. Ölçüm sırasında arka plan yükü hafifti.

## Lisans ve Yazar

`crates/` altındaki kodlar [Apache 2.0](LICENSE-APACHE) ya da [MIT](LICENSE-MIT) ile kullanılabilir. Diğer belgeler ve görseller: © 2026 Mekserina Karaosmanoğlu.

KaleOS'u **Mekserina Karaosmanoğlu** ([@mekserina](https://github.com/mekserina)) tasarlıyor ve geliştiriyor.
