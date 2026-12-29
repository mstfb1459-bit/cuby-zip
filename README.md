# Cuby Zip

[English below](#english)

**İndir / Download:** [CubyZip-Setup.exe](indir/CubyZip-Setup.exe) (Windows 10/11, Türkçe ve İngilizce kurulum / English and Turkish installer)

Kurmadan kullanmak istersen / Portable: [CubyZip.exe](indir/CubyZip.exe)

Proje klasörlerin diski mi dolduruyor? Cuby Zip onları tek bir `.cuby` paketine küçültür, sonra paketi açmadan içindeki tek dosyayı okur, ekler, siler ve yalnız değişenleri günceller. Bilgisayarındaki zip, 7z ve rar arşivlerini de tek listede gösterir. Windows 10 ve 11 için ücretsiz ve açık kaynaktır. Rust ile yazıldı, MIT lisanslıdır. Türkçe ve İngilizce kullanılır.

Yapan: Claude Opus 5.6 (programı tasarlayıp yazdı, gerçek ekranda denedi) ve Claude Sonnet 5.6 (videolar, kapaklar ve video metinleri).

- Paketle: üç seçenek var, Hızlı, Dengeli ve En küçük. Aynı içerik bir kez saklanır
- Güncelle: klasörü baştan sıkıştırmaz, yalnız yeni ve değişen dosyaları ekler
- Tek dosya oku: paketi açmadan yazıyı ve resmi önizle, bir programla aç, değiştirirsen pakete geri yaz
- Ara: C ve D dahil disklerindeki bütün arşivlerin içinde dosya adı ara
- Sağ tık: Windows'ta dosya, klasör ve arşivlerde "Cuby Zip" menüsü. Paketle, zip yap, buraya çıkar, kendi klasörüne çıkar
- Geri al: paketteki son değişikliği tek tıkla geri al
- Durdur: yarıda kesilen paket bozulmaz, Güncelle kaldığı yerden tamamlar
- Komut satırı: aynı motor [cz.exe](indir/cz.exe) ile de çalışır, yaptığı işler pencerede görünür
- Rengini sen seçersin: hazır paletler, istediğin ana renk ve arka plan

## Kurulum

1. `CubyZip-Setup.exe` dosyasını indir ve aç. Yönetici izni istemez.
2. Program imzalı olmadığı için Windows "bilinmeyen uygulama" uyarısı gösterebilir. İstersen Ek bilgi > Yine de çalıştır ile devam et.
3. Başlat menüsü ve istersen masaüstü kısayolu, `.cuby` simgesi ve sağ tık menüsü kurulumla hazır olur.

Güncellemek için yeni kurulum dosyasını eskisinin üstüne çalıştır, ayarların kalır. Kaldırmak için Windows Ayarlar > Uygulamalar > Cuby Zip.

## Ne kadar küçülür?

İçindekine göre değişir. Yazı, kod ve derleme dosyaları çok küçülür; video, fotoğraf ve hazır arşivler zaten sıkışıktır, neredeyse hiç küçülmez. Bizim örnek klasörlerimiz (Intel i7-870, 4 çekirdek, dosyalar bellekte hazırken):

| Örnek klasör | Önce | Dengeli | En küçük |
|---|---|---|---|
| Derleme dosyaları | 270 MB | 44,2 MB, 3,1 sn | 28,7 MB, 22,7 sn |
| Proje klasörleri | 147 MB | 48,4 MB, 3,1 sn | 38,7 MB, 21,3 sn |
| Çoğu sıkışık karışık dosya | 114 MB | 74,7 MB, 1,9 sn | 73,1 MB, 16 sn |

7-Zip'in en yüksek ayarı aynı derleme klasörünü 23,3 MB yaptı ama 53,6 saniye sürdü. Cuby Zip'in farkı en küçük dosya değil; hızlı paketleme, tek dosya okuma ve yalnız değişeni güncellemedir.

## Güvenlik

- Paketlemek asıl dosyalarını silmez. Asılları silme ayrı bir düğmedir: önce sorar, her dosyayı paketteki hâliyle birebir karşılaştırır.
- Güncelle, klasörden sildiğin dosyayı paketten silmez.
- Her parça bir sağlama koduyla saklanır; Doğrula bütün paketi okuyup kontrol eder.
- İnternete bir şey göndermez. Ayarlar ve kayıt `%LOCALAPPDATA%\Corseus\CubyZip` klasöründe durur.
- Yeni bir biçimdir. Önemli dosyalarının başka bir yedeği de olsun.

## Bilmen iyi olur

- 7z ve rar okumak, zip içinde gezmek için bilgisayarda [7-Zip](https://www.7-zip.org) kurulu olmalı. `.cuby` paketleri ve zip yapmak için gerekmez.
- İlk açılışta diskler arka planda bir kez taranır; dolu ve dönen bir diskte 10 dakikayı geçebilir. Bu sırada program kullanılır, bir iş verince tarama yer açar, sonra sürer.
- Zip, 7z ve rar arşivlerinin içi değiştirilmez, okunur ve çıkarılır. Şifreli paket yapılmaz.
- Kurmadan kullanırsan sağ tık menüsü ve dosya simgesi program ilk açılınca eklenir. Bu kopyayı silmeden önce Ayarlar > Genel'den kapat, iz kalmaz. Başka klasöre taşırsan bir kez aç, menü yeni yerini bulur.

## Derleme

1. [Rust](https://rustup.rs) kur, `x86_64-pc-windows-gnu` araç takımını seç.
2. mingw-w64 kur ve `bin` klasörünü PATH'e ekle (`gcc` ve `windres` gerekir).
3. Bu klasörde `cargo build --release` çalıştır.

Program `target\release\CubyZip.exe`, komut satırı `target\release\cz.exe` olarak çıkar. Klasör yolunda Türkçe harf varsa derlemeden önce `CARGO_TARGET_DIR` ile sade bir yol ver, örneğin `C:\derleme`.

Kurulum dosyası için [Inno Setup 7](https://jrsoftware.org/isinfo.php) kur ve `ISCC kurulum\kurulum.iss` çalıştır. Derleme başka klasördeyse `/DKaynak=C:\derleme\release` ekle.

## Lisans

MIT, bkz. `LICENSE`. Kullanılan hazır parçalar: eframe/egui (pencere), zstd, liblzma, flate2 ve zip (sıkıştırma), blake3 (sağlama), image (resim önizleme), Inno Setup (kurulum).

---

## English

Are your project folders filling up the disk? Cuby Zip shrinks them into one `.cuby` package, then reads, adds or deletes a single file without unpacking, and updates only what changed. It also lists the zip, 7z and rar archives on your computer in one place. Free and open source for Windows 10 and 11, written in Rust, MIT licensed, in English and Turkish.

Built by Claude Opus 5.6 (designed and wrote the app, tested it on a real screen) and Claude Sonnet 5.6 (videos, covers and video texts).

- Pack: choose Fast, Balanced or Smallest. Identical content is stored once
- Update: adds only new and changed files instead of packing the folder again
- Read one file: preview text and pictures without unpacking, open it in another program, write your change back
- Search: find a file name inside every archive on your drives
- Right click: a "Cuby Zip" menu on files, folders and archives in Windows. Pack, make a zip, extract here, extract to its own folder
- Undo: take back the last change in a package with one click
- Stop: a package stopped halfway is not broken, Update finishes the rest
- Command line: the same engine runs as [cz.exe](indir/cz.exe), and the window shows what it does
- Pick your own look: ready palettes, any main color and any background

### Install

1. Download and open `CubyZip-Setup.exe`. It does not ask for administrator rights.
2. The app is not signed, so Windows may show an "unrecognized app" warning. If you want to go on, choose More info > Run anyway.
3. The Start menu shortcut, an optional desktop shortcut, the `.cuby` icon and the right-click menu are ready after setup.

To update, run the new setup over the old one; your settings stay. To remove it, use Windows Settings > Apps > Cuby Zip.

### How much smaller?

It depends on what is inside. Text, code and build files shrink a lot; videos, photos and existing archives are already compressed and barely shrink. Our sample folders (Intel i7-870, 4 cores, files already in memory):

| Sample folder | Before | Balanced | Smallest |
|---|---|---|---|
| Build files | 270 MB | 44.2 MB, 3.1 s | 28.7 MB, 22.7 s |
| Project folders | 147 MB | 48.4 MB, 3.1 s | 38.7 MB, 21.3 s |
| Mixed, mostly compressed | 114 MB | 74.7 MB, 1.9 s | 73.1 MB, 16 s |

7-Zip at its highest setting made the same build folder 23.3 MB, but took 53.6 seconds. What sets Cuby Zip apart is not the very smallest file; it is quick packing, reading one file and updating only what changed.

### Safety

- Packing does not delete your originals. Deleting them is a separate button: it asks first and compares every file with the packed copy.
- Update does not remove a file from the package when you delete it from the folder.
- Every piece is stored with a checksum; Verify reads and checks the whole package.
- It sends nothing to the internet. Settings and the log are kept in `%LOCALAPPDATA%\Corseus\CubyZip`.
- This is a new format. Keep another backup of important files.

### Good to know

- [7-Zip](https://www.7-zip.org) must be installed to read 7z and rar and to look inside zip files. It is not needed for `.cuby` packages or for making a zip.
- On first start your drives are scanned once in the background; a full spinning disk can take more than 10 minutes. You can use the app meanwhile: the scan steps aside for your job, then continues.
- Zip, 7z and rar archives are read and extracted, not edited. Packages cannot be password protected.
- With the portable file, the right-click menu and file icon are added when the app first opens. Turn them off in Settings > General before you delete it and nothing is left behind. If you move it, open it once so the menu finds it.

### Build

1. Install [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnu` toolchain.
2. Install mingw-w64 and add its `bin` folder to PATH (`gcc` and `windres` are needed).
3. Run `cargo build --release` in this folder.

The app is written to `target\release\CubyZip.exe` and the command line to `target\release\cz.exe`. If the folder path has non-English letters, set `CARGO_TARGET_DIR` to a plain path first, for example `C:\derleme`.

For the installer, get [Inno Setup 7](https://jrsoftware.org/isinfo.php) and run `ISCC kurulum\kurulum.iss`. If you built to another folder, add `/DKaynak=C:\derleme\release`.

### License

MIT, see `LICENSE`. Uses eframe/egui (window), zstd, liblzma, flate2 and zip (compression), blake3 (checksums), image (picture preview) and Inno Setup (installer).
