# hqxDPI

[![Release](https://img.shields.io/github/v/release/HeLLYhqx/hqxDPI?color=10B981&label=S%C3%BCr%C3%BCm)](https://github.com/HeLLYhqx/hqxDPI/releases/latest)
[![License](https://img.shields.io/badge/Lisans-Apache%202.0-06B6D4)](hqxDPI/licenses/LICENSE-hqxDPI.txt)

Windows 10 ve Windows 11 için **Rust** ile sıfırdan geliştirilmiş, ultra düşük kaynak tüketimli (`%0` boşta ve sistem tepsisinde CPU), **cerrahi DPI aşma** ve **Şifreli DNS (DoH)** masaüstü uygulaması.

> **Önemli:** `hqxDPI` bir VPN veya proxy değildir; trafiğinizi başka bir ülkenin sunucusuna yönlendirmez. İndirme hızınız düşmez ve oyunlarda ping artmaz.

---

## Öne Çıkan Özellikler

* **Cerrahi Anti-Cheat & Banka Kalkanı:** Oyunların kullandığı UDP portlarına çekirdek filtresinde hiç dokunmaz (`0 ms` etki). **Riot Vanguard** (Valorant / LoL), **VAC Live** (CS2), **BattlEye**, **EasyAntiCheat**, e-Devlet ve Türk bankaları tüm modlarda tamamen dokunulmaz kalır. Motor durdurulduğunda `WinDivert64.sys` sürücüsü RAM'den otomatik olarak boşaltılır.
* **Sadece Seçili Siteler (Whitelist) & Blacklist:** Varsayılan olarak yalnızca seçili temiz platformlar (**Discord**, **Roblox**, isteğe bağlı **Sosyal & Araçlar**) için çalışır; yetişkin/+18 site listesi içermez. Tek tıkla Genel + Hariç Tutulanlar (Blacklist) moduna geçilebilir.
* **Yerleşik Şifreli DNS (RFC-8484 DoH) & İSS Profilleri:** Türk Telekom, TurkNet, Superonline Fiber, Kablonet / Vodafone hazır profilleri, **"Otomatik Analiz & En Uygun Profili Bul"** testi ve Cloudflare (`1.1.1.1`), Quad9 (`9.9.9.9`), Google (`8.8.8.8`), AdGuard Şifreli DNS desteği.
* **Tek Klasör, Sıfır `.bat` Dosyası:** İsteğe bağlı tek tıkla **Windows Arka Plan Servisi** kurulumu/kaldırılması, Spotify tarzı **Sistem Tepsisine Küçültme** (varsayılan kapalı, ayarlardan açılabilir) ve **Windows Başlangıcında Tepside Otomatik Başlatma**.
* **Modern "Cyber-Glass Bento" Arayüz:** Windows 11 yerel koyu başlık çubuğu, Koyu/Açık tema seçimi, canlı ağ mimarisi diyagramı ve pencere boyutu değiştikçe bozulmayan responsive tasarım.

---

## Kurulum & Kullanım

1. Sağ taraftaki **[Releases](../../releases)** bölümünden en güncel `hqxDPI-v*-portable-win64.zip` dosyasını indirin.
2. ZIP dosyasını istediğiniz bir klasöre çıkarın (ör. `D:\hqxDPI`).
3. **`hqxDPI.exe`** dosyasına çift tıklayın, yönetici onayını verin ve **Komuta Merkezi** ekranındaki kalkan butonuna basın.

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

### 2. VirusTotal'de neden 1–3 antivirüs motoru (`!ml` / `ML`) uyarısı gösterebilir?
VirusTotal'de `Trojan:Win32/Wacatac.B!ml`, `ML.Attribute` veya `malicious_confidence` gibi uyarılardaki **`!ml` / `ML` eki** gerçek bir virüs imzası değil, **Makine Öğrenmesi (Yapay Zeka) tahminidir (False Positive / Yanlış Alarm)**. Bunun 3 teknik sebebi vardır:
1. **Ağ Paket Katmanı (`WinDivert`):** Uygulama, İSS DPI engellerini aşmak için Microsoft dijital imzalı açık kaynaklı `WinDivert64.sys` sürücüsünü kullanır.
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
