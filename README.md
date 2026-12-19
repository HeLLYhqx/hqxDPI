<div align="center">

# hqxDPI

**Windows 10 & 11 için Rust ile geliştirilmiş, ultra hafif (`%0` boşta CPU), sıfır `.bat` dosyalı cerrahi DPI aşma ve Şifreli DNS (DoH) masaüstü uygulaması.**

[![Release](https://img.shields.io/github/v/release/HeLLYhqx/hqxDPI?color=10B981&label=S%C3%BCr%C3%BCm)](https://github.com/HeLLYhqx/hqxDPI/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-0EA5E9)](https://github.com/HeLLYhqx/hqxDPI/releases/latest)
[![Language](https://img.shields.io/badge/Rust-Native%20UI-F97316)](src/main.rs)
[![License](https://img.shields.io/badge/Lisans-Apache%202.0-06B6D4)](hqxDPI/licenses/LICENSE-hqxDPI.txt)

<br>

<img src="docs/screenshots/komuta-merkezi.jpg" alt="hqxDPI Komuta Merkezi — Servis Kalkanı Aktif" width="880" />

*Komuta Merkezi: Canlı Ağ Mimarisi, anlık DPI/DoH sayaçları, etkinlik günlüğü ve `0.0 ms` Oyun Kalkanı.*

</div>

> **Önemli:** `hqxDPI` bir VPN veya proxy değildir; trafiğinizi başka bir ülkenin sunucusuna yönlendirmez. İndirme hızınız düşmez ve oyunlarda ping artmaz.

---

## Öne Çıkan Özellikler

* **Cerrahi Anti-Cheat & Banka Kalkanı:** Oyunların kullandığı UDP portlarına çekirdek filtresinde hiç dokunmaz (`0 ms` etki). **Riot Vanguard** (Valorant / LoL), **VAC Live** (CS2), **BattlEye**, **EasyAntiCheat**, e-Devlet ve Türk bankaları tüm modlarda tamamen dokunulmaz kalır. Koruma durdurulduğunda `WinDivert64.sys` sürücüsü RAM'den otomatik olarak boşaltılır.
* **Sadece Seçili Siteler (Whitelist) & Blacklist:** Varsayılan olarak yalnızca seçili platformlar (**Discord**, **Roblox**, isteğe bağlı **Sosyal & Araçlar**) için çalışır. Tek tıkla Genel Mod + Hariç Tutulanlar (Blacklist) moduna geçilebilir.
* **Yerleşik Şifreli DNS (RFC-8484 DoH) & İSS Profilleri:** Türk Telekom, TurkNet, Superonline Fiber, Kablonet / Vodafone hazır profilleri, **"Otomatik Analiz & En Uygun Profili Bul"** testi ve Cloudflare (`1.1.1.1`), Quad9 (`9.9.9.9`), Google (`8.8.8.8`), AdGuard Şifreli DNS desteği.
* **Tek Klasör, Sıfır `.bat` Dosyası:** İsteğe bağlı tek tıkla **Windows Arka Plan Servisi** kurulumu/kaldırılması, Spotify tarzı **Sistem Tepsisine Küçültme** (`%0.0` CPU, varsayılan kapalı) ve **Windows Başlangıcında Tepside Otomatik Başlatma**.
* **Modern "Cyber-Glass" Arayüz:** Windows 11 yerel başlık çubuğuyla tam uyumlu Koyu/Aydınlık tema seçimi, canlı ağ akış diyagramı ve pencere boyutu değiştikçe bozulmayan responsive tasarım.

---

## Arayüz & Özellik Turu

### 1. Site Kalkanı — Whitelist / Blacklist & Yerleşik Anti-Cheat Koruması
Varsayılan **Whitelist (Sadece Seçili Siteler)** moduyla yalnızca ihtiyacınız olan platformların trafiği işlenir; diğer siteler ve oyunlar hiç etkilenmez. Tek tıkla **Discord Paketi** (Görevler menüsü ve CDN alan adları dahil), **Roblox Paketi** veya **Sosyal & Araçlar** açılıp kapatılabilir; dilediğiniz alan adını ekleyebilir veya arayabilirsiniz. Alt bölümdeki **Yerleşik Anti-Cheat & Banka Kalkanı** tüm modlarda aktiftir.

<img src="docs/screenshots/site-kalkani.jpg" alt="hqxDPI Site Kalkanı — Whitelist, Hazır Paketler ve Anti-Cheat Kalkanı" width="880" />

### 2. İSS Profilleri & Şifreli DNS (RFC-8484 DoH)
İnternet sağlayıcınız için hangi ayarın çalıştığını deneme-yanılma yaparak aramak yerine **Otomatik Analiz & En Uygun Profili Bul** butonuyla hattınıza en uygun profili saniyeler içinde tespit edebilirsiniz. **Genel Türkiye**, **Superonline Mod 1 / Mod 2**, **Kablonet / Vodafone** ve **Özel Profil** seçeneklerinin yanında yerleşik **Şifreli DNS (DoH)** ile DNS zehirlenmesine karşı Cloudflare, Quad9, Google veya AdGuard üzerinden şifreli çıkış sağlanır.

<img src="docs/screenshots/iss-ve-dns.jpg" alt="hqxDPI İSS Profilleri ve Şifreli DNS (DoH) Ayarları" width="880" />

### 3. Sistem Tepsisi, Başlangıç & Tek Tıkla Windows Servisi
Karmaşık `.bat` dosyaları ve komut satırı pencereleri olmadan tüm yaşam döngüsü tek ekrandan yönetilir:
* **Çarpıya (×) basınca sistem tepsisine küçült:** Spotify tarzı arka plan kullanımı (`%0.0` CPU); varsayılan kapalı gelir, isterseniz açabilirsiniz.
* **Windows başlangıcında otomatik başlat:** Yönetici onayı (UAC) sormadan sistem tepsisinde küçük açılır ve son yapılan ayarla devam eder.
* **Arka Plan Windows Servisi:** Uygulama arayüzünü açık tutmak istemiyorsanız tek tıkla kalıcı Windows servisi olarak kurabilir veya yine tek tıkla sistemden tamamen kaldırabilirsiniz.

<img src="docs/screenshots/sistem-ve-servis.jpg" alt="hqxDPI Sistem Ayarları ve Tek Tıkla Arka Plan Windows Servisi" width="880" />

---

## Kurulum & Kullanım

1. **[Son Sürüm (Releases)](https://github.com/HeLLYhqx/hqxDPI/releases/latest)** sayfasından en güncel `hqxDPI-v*-portable-win64.zip` dosyasını indirin.
2. ZIP dosyasını istediğiniz bir klasöre çıkarın (ör. `D:\hqxDPI`).
3. **`hqxDPI.exe`** dosyasına çift tıklayın, yönetici onayını verin ve **Komuta Merkezi** ekranındaki kalkan butonuna basın.
4. Bağlantı açılmazsa **İSS & Şifreli DNS** sekmesinden **"Otomatik Analiz & En Uygun Profili Bul"** butonuna basmanız yeterlidir.

---

## Güvenlik, Windows 11 Akıllı Uygulama Denetimi ve Antivirüs (SSS)

> **Kısa Özet:** `hqxDPI` **%100 açık kaynak kodludur**, hiçbir reklam, telemetri, veri toplama veya gizli bağlantı içermez. Resmi sürüm dosyaları doğrudan **GitHub'ın kendi Microsoft Windows sunucularında** ([release.yml](.github/workflows/release.yml)) herkesin gözü önünde otomatik olarak derlenir.

### 1. Windows 11 "Akıllı Uygulama Denetimi (Smart App Control)" neden uyarı verebilir?
Windows 11'deki **Akıllı Uygulama Denetimi**, normal Windows Defender Antivirüs'ten ayrı bir **"dijital sertifika kilidi"**dir. Bir `.exe` dosyasının açılması için iki şarttan birini arar:
1. Yıllık **300–500 USD** maliyeti olan kurumsal **EV Kod İmzalama Sertifikası (Code Signing)** ile imzalanmış olması, **veya**
2. Dünya çapında çok uzun süredir yüz binlerce bilgisayarda çalıştırılıp Microsoft bulut veritabanında tanınmış olması.

`hqxDPI` tamamen ücretsiz ve açık kaynaklı bireysel bir proje olduğu için ücretli kurumsal imza sertifikası taşımaz. Bu nedenle **Akıllı Uygulama Denetimi "Açık"** olan bazı Windows 11 bilgisayarlarda dosya henüz yeni olduğu için engellenebilir.
* Windows 10 kullanıcılarında ve Akıllı Uygulama Denetimi kapalı olan Windows 11 sistemlerde doğrudan açılır.
* Eğer bu kilit nedeniyle açılmıyorsa, *Windows Güvenliği → Uygulama ve tarayıcı denetimi → Akıllı Uygulama Denetimi* ayarı kapalı olduğunda çalışır (**Not:** Bu ayar kapatıldığında **Windows Defender Antivirüs** ve Güvenlik Duvarı bilgisayarınızı korumaya normal şekilde devam eder; ancak Windows 11 kuralı gereği bu ayar bir kez kapatılınca sistem sıfırlanmadan geri açılamaz, karar tamamen kullanıcıya aittir).

### 2. VirusTotal'de veya Defender'da neden yapay zeka (`!ml` / `ML`) uyarısı çıkabilir?
`Trojan:Win32/Wacatac.B!ml`, `Behavior:Win32/Execution.A!ml`, `ML.Attribute` veya `malicious_confidence` gibi uyarılardaki **`!ml` / `ML` eki** gerçek bir virüs imzası değil, **Makine Öğrenmesi (Yapay Zeka) tahminidir (False Positive / Yanlış Alarm)**. Bunun teknik sebepleri şunlardır:
1. **Ağ Paket Katmanı (`WinDivert`):** Uygulama, İSS DPI engellerini aşmak için Microsoft WHQL dijital imzalı açık kaynaklı `WinDivert64.sys` sürücüsünü kullanır.
2. **Yönetici & Servis API'leri:** Kullanıcı dostu tek tıkla Windows Servisi kurma (`CreateServiceW`), başlangıç görevi ekleme (`schtasks.exe`) ve şifreli DNS (`WinHttp`) fonksiyonları aynı `.exe` içinde yer alır.
3. **Yeni ve İmzasız Rust Derlemesi:** Yeni derlenen imzasız Rust/Go uygulamaları, bulut geçmişi oluşana kadar bazı yapay zeka filtrelerinde yanlış alarm üretebilir.
4. **Servis Kurulumunda `Behavior:Win32/Execution.A!ml` Uyarısı:** İsteğe bağlı **"Servis Olarak Kur & Başlat"** butonuna basıldığında imzasız `.exe` kendi kendini Windows Servisi (`LocalSystem`) olarak kaydettiği için Windows Defender Davranış Kalkanı yanlışlıkla uyarı verebilir. Bu durumda *Windows Güvenliği → Koruma Geçmişi* üzerinden **"Cihazda izin ver"** seçebilir veya `hqxDPI` klasörünü Dışlamalara ekleyebilirsiniz. İsterseniz servis kurmadan doğrudan normal **Uygulama + Sistem Tepsisi** modunu da kullanabilirsiniz.

### 3. Kendim Nasıl Doğrulayabilirim?
* **Tüm kaynak kod açıktır:** `src/` klasöründeki tüm Rust kodlarını satır satır inceleyebilirsiniz.
* **Şeffaf GitHub Actions Derlemesi:** `Releases` bölümündeki `.zip` ve `.sha256` dosyaları kişisel bir bilgisayardan değil, doğrudan GitHub'ın resmi `windows-latest` sunucularında [.github/workflows/release.yml](.github/workflows/release.yml) dosyasıyla otomatik üretilir.
* **Kendi Bilgisayarınızda Derleyebilirsiniz:**
  ```powershell
  cargo test
  cargo build --release
  ```
  Derlenen `target/release/hqxDPI.exe` dosyasını `hqxDPI/` klasörünün içine kopyalayarak kendi derlediğiniz ikili dosyayı kullanabilirsiniz.

---

## Lisanslar

* **hqxDPI:** [Apache License 2.0](hqxDPI/licenses/LICENSE-hqxDPI.txt) — `Copyright 2026 hqx (hqxDPI)`
* **WinDivert 2.2:** [GNU LGPL v3.0](hqxDPI/licenses/LICENSE-WinDivert.txt) — Değiştirilmemiş ve dijital imzalı `drivers/WinDivert.dll` + `drivers/WinDivert64.sys` dinamik olarak yüklenir ([basil00/WinDivert](https://github.com/basil00/WinDivert)).
