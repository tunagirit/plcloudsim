# Sürümleme kuralı

Bu kural Renstek'in tüm projelerinde geçerlidir. Her yayında kendiliğinden uygulanır, numara için ayrıca onay istenmez.

- **İlk yayın:** `0.1.0`
- **Düzeltme (patch):** küçük hata düzeltmesi, performans ya da ufak arayüz ayarı üçüncü haneyi artırır: `0.1.1`, `0.1.2`, …, `0.1.9`, `0.1.10`
- **Yeni özellik (minor):** ikinci haneyi artırır, üçüncüyü sıfırlar: `0.2.0`, `0.3.0`
- **Yeni sürümden sonraki düzeltmeler:** `0.2.1`, `0.2.2`, …
- **`1.0.0`'a geçilmez**, `0.x.x` düzeninde kalınır. Harfli numara (`0.1.1a`) kullanılmaz.

Akış: `0.1.0` → `0.1.1` / `0.1.2` (düzeltmeler) → `0.2.0` (yeni özellik) → `0.2.1` (düzeltmeler)

Geçmiş sürümler de bu kurala göre numaralandı, eşleme `SURUMLER.md` dosyasında. Bu projenin bugünkü numarası: `0.3.1`

# Yayın düzeni

Bu düzen de Renstek'in tüm projelerinde geçerlidir; yeni uygulamalar ve sonraki yayınlar hep böyle hazırlanır.

- **Simge:** iOS tipi yuvarlak köşeli kare. Köşe eğrisi `renstek-pms/assets/icon.svg` içindeki zemin yoluyla aynıdır (yarıçap yaklaşık %22,4), zemin turuncu `#F26B1F`, çizim beyaz. Windows, Linux ve web simgeleri kenar boşluksuz; macOS `.icns` kenar boşluklu; iPhone (`apple-touch-icon`) ve maskable simgeler tam kare kalır, çünkü köşeyi sistem yuvarlar.
- **README:** en üstte `docs/afis.png` (koyu zemin, solda simge, ad ve İngilizce tanıtım, sağda gerçek ekran görüntüsü). Altında aç / indir düğmeleri, kullanılan dillerin logolu rozetleri, sürüm, platform ve lisans rozetleri. Önce İngilizce, sonra Türkçe anlatım. Kaynaktan derleme ve geliştirme bilgisi yazılmaz, kurulum adımları yazılır.
- **Lisans:** tüm hakları saklıdır. `LICENSE` dosyası olur, README'nin altında da yazar.
- **Sürüm:** yukarıdaki sürümleme kuralı uygulanır; değişiklik günlüğü ya da yayın notu güncellenir ve kurulum dosyaları GitHub Releases'e konur.
- **Launcher:** masaüstü uygulaması Renstek Launcher'a eklenir. Launcher ile kurulan uygulamada uygulama içi güncelleme kapanır, Launcher yoksa açık kalır.
- **Profil:** yeni ürün `tunagirit/tunagirit` README'sindeki listeye eklenir.
