# Kế hoạch: Photo, loại nội dung thứ năm

> Viết bằng tiếng Việt như các kế hoạch trước. Mã, chú thích, commit và tài liệu khác vẫn bằng tiếng Anh.

**Trạng thái (2026-12-31):** giai đoạn 0–5 xong, mỗi giai đoạn một nhánh, chưa gộp vào `main`. Còn lại là mục 7 và quyết định về H.265 cho bản image.

## 1. Mục tiêu

Người dùng ngồi ở sofa, cầm tay cầm, mở tab **Photos**, tìm được ảnh theo album hoặc theo tháng, xem toàn màn hình, và chiếu cả album kèm nhạc.

Photo ngang hàng với game, video, nhạc và truyện: cùng cách duyệt, yêu thích, bộ sưu tập, tìm kiếm, bộ lọc, ẩn, theme.

**Không làm:** chỉnh sửa, xoá hoặc di chuyển ảnh; nhận diện khuôn mặt; bản đồ; đồng bộ đám mây; RAW.

## 2. Đã quyết định

1. **Xem ảnh trong một chương trình riêng, `photo-viewer`**, theo mô hình `comic-reader`. Hub không mở ảnh gốc, chỉ hiện ảnh thu nhỏ do `photo-viewer` làm.
2. **Mỗi ảnh là một mục trong thư viện, mỗi thư mục là một album.**
3. **Sửa quy tắc:** AGENT.md điều 1 và 3 (bốn thành năm loại, thêm `photo-viewer`); ADR-0017 có ngoại lệ là Hub nhớ ngày chụp của ảnh.
4. **Ảnh không vào kệ *Continue*** và không có trạng thái mới, đang xem, đã xong.
5. **Tự quét thư mục Pictures**, trừ `Pictures/Credenza` (đã có tab Captures).
6. **Video lẫn trong album:** bỏ qua lúc đầu, làm ở giai đoạn 4.
7. **HEIC làm ở giai đoạn 3.** Giai đoạn 0 chỉ thử xem giải mã được không.

## 3. Số đo dẫn tới thiết kế (2026-12-31, máy này, NVMe, 16 luồng)

| Việc, với 20.000 mục | Kết quả | Thiết kế |
|---|---|---|
| Mở, đóng, đổi tab, lọc trong Hub | dưới 17 ms | Mỗi ảnh là một mục được |
| Nhận một thư viện mới (`a finished scan`) | 50–93 ms | **Không** báo từng ảnh thu nhỏ qua thư viện, xem 4.3 |
| Hỏi ngày sửa và kích thước tệp | 0,06 s | Làm ở mỗi lần quét được |
| Đọc 64 KB đầu mỗi tệp, chưa có trong RAM | 6,9 s với 1 luồng; 1,3 s với 8 luồng | EXIF đọc nền, rồi nhớ lại |
| Thu nhỏ một ảnh 12 MP (ImageMagick, một nhân) | 0,16–0,35 s | Ảnh đang hiện làm trước, còn lại làm khi rảnh |
| Một ảnh thu nhỏ, cạnh dài 640 px | 65 KB (ảnh nhiễu nhân tạo) | 20.000 ảnh khoảng 1,3 GB |

Đo thêm ở giai đoạn 0:

| Việc | Kết quả | Thiết kế |
|---|---|---|
| Biên dịch cửa sổ với bốn, rồi năm theme (máy này) | 254 ms, rồi 292–295 ms | Mỗi theme khoảng 40 ms; không cần biên dịch sau |
| Mở Hub đến cửa sổ chính, thư viện nhỏ (máy ảo) | 690–725 ms | Theme thứ năm thêm khoảng 6%. Đo lại với bản thật ở cuối giai đoạn 2 |
| Nhận ảnh thu nhỏ trong lưới 20.000 thẻ, dò mọi thẻ | 8–12 ms cho 4 ảnh | **Chỉ dò những hàng lưới vừa hỏi**, xem 4.3 |
| Như trên, chỉ dò hàng vừa hỏi | dưới 1 ms, một lần 10 ms | Không phải chia *Tất cả ảnh* theo năm |
| Quét 20.000 truyện nằm trong một thư mục | 19,7 s | `named()` dò cả thư mục cho mỗi tệp. `photos.rs` **không** được làm vậy |
| Giải mã HEIC 12 MP của iPhone 7 và 15 Pro trong Flatpak | 102 và 157 ms | `libheif` 1.23.1 của runtime và `libde265` của `codecs-extra` dùng được, không phải đóng gói thêm |
| Hướng xoay của hai ảnh đó | Một ảnh ghi trong tệp (`irot`), một ảnh chỉ ghi trong EXIF và hiện nằm ngang | Tệp HEIF không có `irot`/`imir` thì phải xoay theo EXIF; có thì bỏ qua EXIF |
| Màu của hai ảnh đó | Display P3 | Phải đổi màu theo hồ sơ ICC. JPEG của iPhone cũng có thể như vậy, nên làm từ 1.2 |
| HEVC khi không có `codecs-extra` | Không có bộ giải mã, `libheif` báo lỗi | Hỏi `libheif` lúc chạy, không đoán theo nơi cài |

Máy ảo không có card đồ hoạ nên bộ xử lý phải vẽ: ở đó có khung hình tới 60–150 ms, kể cả khi mọi ảnh thu nhỏ đã có sẵn. Vì vậy
số đo trên là phần việc do ảnh đến gây ra, không phải tốc độ khung hình trên máy thật.

Trong bảng đầu, số đo thứ ba và thứ tư dùng các tệp có sẵn trên ổ, không phải ảnh thật. **Chưa đo:** ổ HDD, ổ mạng, máy yếu (J4125), ảnh thật từ điện thoại.

## 4. Thiết kế

### 4.1 Các phần

| Phần | Việc |
|---|---|
| `photo-viewer` (crate mới, chương trình) | Xem, phóng, trình chiếu; làm ảnh thu nhỏ. Dùng được khi không có Hub |
| `hub-picture` (crate mới, thư viện) | Thu phóng ảnh, cắt dải cho card đồ hoạ, chuyển động mượt. Tách từ `comic-reader`, nay có hai nơi dùng (ADR-0044) |
| `hub-library/src/photos.rs` | Tìm ảnh, gom album, đọc EXIF |
| `hub-store` | Bảng nhớ ngày chụp |
| `hub-players/src/photo/` | Lệnh mở và những gì chương trình nói |
| `hub-pipe/src/photo.rs` | Tin nhắn hai chiều |
| `hub-display/ui/themes/gallery` | Theme mặc định của tab Photos |

### 4.2 Thư viện

- `ContentKind::Photo` đứng cuối. `ItemDetails::Photo { album, taken }`.
- **Album** là thư mục trực tiếp chứa ảnh, nhận dạng bằng đường dẫn tính từ thư mục gốc, ví dụ `2024/Đà Lạt`. Nhờ vậy hai thư mục trùng tên không bị gộp. Trên màn hình chỉ hiện `Đà Lạt`. Ảnh nằm ngay ở thư mục gốc không thuộc album nào.
- **Ngày chụp:** EXIF, rồi ngày trong tên tệp (`IMG_20240612_…`), rồi ngày sửa tệp.
- **Thứ tự:** *Tất cả ảnh* mới nhất trước. Trong album thì cũ nhất trước, như diễn biến của chuyến đi. LB/RB nhảy theo tháng.
- **Bìa album:** ảnh do `info.xml` hoặc người dùng chọn, rồi `cover`/`folder`, rồi ảnh đầu tiên. Ảnh làm bìa vẫn nằm trong album, vì không được giấu ảnh của người dùng.
- **Quét:** lần đầu chỉ liệt kê tệp, ngày chụp tạm lấy từ tên hoặc ngày sửa. EXIF đọc trên luồng nền, vào thư viện theo đợt lớn, rồi lưu với khoá là đường dẫn, ngày sửa và kích thước. Lần mở sau không đọc lại.

### 4.3 Ảnh thu nhỏ

Bìa truyện hiện nay được báo qua `Session::add_covers`, mỗi 0,5 giây một lần, mỗi lần dựng lại thư viện. Với 20.000 ảnh thì mỗi lần mất khoảng 50 ms trên luồng giao diện, kéo dài nhiều phút: sẽ giật. Vì vậy ảnh đi đường khác:

1. Mỗi ảnh biết ngay tệp thu nhỏ của mình nằm ở đâu (`artwork/photos/<id>-<ngày sửa>.jpg`), dù tệp chưa có.
2. Khi giao diện cần mà tệp chưa có, `ImageStore` ghi là *đang chờ*, không phải *hỏng*, và Hub hỏi `photo-viewer thumbnails`.
3. Làm xong tệp nào thì chỉ thẻ đó vẽ lại, và chỉ tìm nó trong những hàng lưới vừa hỏi. Thư viện không đổi.
4. Lúc rảnh, phần còn lại được làm bằng một luồng. Dừng hẳn khi có game hoặc video.

Ảnh thu nhỏ đã xoay đúng chiều. Tệp của ảnh đã đổi hoặc đã mất thì xoá, trừ khi cả thư mục gốc không có mặt (ổ chưa cắm).

### 4.4 Mở ảnh

Hub đưa **danh sách đang xem, đúng thứ tự đang hiện**, qua một tệp, kèm vị trí bắt đầu. Nhờ vậy trái/phải và trình chiếu chạy đúng cho album, bộ sưu tập, kết quả tìm kiếm hay yêu thích.

| Từ | Tin nhắn | Ý nghĩa |
|---|---|---|
| Hub | `aside`, `decorated` | Như `comic-reader` |
| Hub | `favorites` `paths` | Ảnh nào đang được yêu thích |
| Hub | `want` `photos` | Chỉ với `thumbnails`: cần những ảnh này, thay cho lần hỏi trước |
| Viewer | `showing` `path` | Đang ở ảnh này; khi về, Hub đặt tiêu điểm vào đó |
| Viewer | `marked` `path`, `on` | Người dùng đổi yêu thích |
| Viewer | `made`, `failed` `path` | Ảnh thu nhỏ đã xong, hoặc không làm được |

Nhạc nền vẫn chạy khi xem ảnh, như khi đọc truyện.

### 4.5 Nút bấm (theo ADR-0077)

| Tay cầm | Việc |
|---|---|
| Trái / Phải | Ảnh trước / sau; khi đang phóng thì di chuyển |
| LT / RT | Thu / phóng |
| LB / RB | Lùi / tiến mười ảnh |
| A | Chạy / dừng trình chiếu |
| X | Yêu thích |
| Select | Menu |
| B | Bỏ phóng; hoặc về Hub |

Mọi thứ nút làm được đều có trong menu, vì không có chữ gợi ý trên màn hình.

### 4.6 Riêng tư

- Không gì về ảnh được gửi ra mạng: không có dịch vụ metadata nào cho loại này, và có test giữ điều đó.
- Không đọc, không hiện, không lưu toạ độ GPS.
- Không ghi vào thư mục ảnh của người dùng.

### 4.7 Clip trong album (thiết kế của 4.1)

- **Clip là một mục loại ảnh:** `ItemDetails::Photo { album, taken, is_clip }`. Nhờ vậy nó đứng đúng chỗ theo thời gian, vào được yêu thích, bộ sưu tập và tìm kiếm như ảnh, mà không lẫn vào tab Video hay kệ *Continue*. Chỉ quét clip trong thư mục ảnh.
- **Ngày quay:** đọc trong tệp MP4 và MOV (`mvhd`, giờ UTC), rồi ngày trong tên, rồi ngày sửa. Đọc nền và nhớ lại, cùng đường với EXIF. Toạ độ trong tệp không được đọc.
- **Bìa:** `photo-viewer thumbnails` vẫn giữ hàng đợi. Gặp clip thì nó chạy mpv lấy một khung hình. Hub cho nó biết mpv ở đâu.
- **Mở clip từ Hub:** mpv phát, do Hub mở, như video nhưng không nhớ chỗ đang xem. Xong thì về đúng ô.
- **Trong `photo-viewer`:** clip hiện bằng bìa của nó với dấu ▶. Bấm A thì nó báo `play` rồi thoát; Hub mở mpv, hết clip thì mở lại `photo-viewer` ở chỗ cũ. Hub chỉ có một trình phát giữ màn hình, nên hai chương trình không bao giờ chạy chồng lên nhau.
- **Trình chiếu gặp clip:** phát hết clip rồi chiếu tiếp từ mục sau. Người xem thoát khỏi clip thì trình chiếu dừng ở clip đó. Clip hỏng chỉ được thử một lần, rồi trình chiếu bỏ qua nó.
- **Nhạc:** clip có tiếng, nên nhạc dừng khi phát, như với video.
- **Live Photo:** ảnh và clip cùng tên trong một thư mục là một ô, chỉ có ảnh, nếu clip không quá 16 MB. Ảnh không hiện được trên máy đó thì clip được giữ.
- **Không có Hub** thì `photo-viewer` bỏ qua clip, như bây giờ.

## 5. Các giai đoạn

Mỗi giai đoạn một nhánh, nối tiếp nhau: `photo-0-try`, `photo-1-viewer`, … Chỉ merge vào `main` khi bạn đồng ý. Giai đoạn nào cũng phải qua `make check` và chạy thật trong máy ảo (`scripts/vm`), cả toàn màn hình lẫn trang trí.

### Giai đoạn 0: thử những chỗ có thể làm hỏng thiết kế

**Mục tiêu:** biết chắc thiết kế đứng vững trước khi viết phần lớn mã. Mã ở đây bỏ đi, trừ 0.1.

- [x] **0.1 Ảnh mẫu.** `scripts/sample-library.py photos`: ảnh tự do, đủ tám hướng xoay EXIF, có và không có ngày, panorama, ảnh 48 MP, tệp hỏng, tên tiếng Việt, hai album trùng tên. Thêm một chế độ sinh 20.000 ảnh nhỏ.
  *Đạt khi* chạy lại cho cùng kết quả.
- [x] **0.2 Theme thứ năm.** Đo thời gian mở Hub khi biên dịch năm theme thay vì bốn.
  *Đạt khi* chậm thêm không quá 15%. Nếu quá, tìm cách biên dịch tab Photos sau khi Home đã hiện.
- [x] **0.3 Lưới 20.000 thẻ.** Cuộn nhanh, nhảy tháng, với ảnh thu nhỏ đến dần theo 4.3.
  *Đạt khi* không có khung hình nào quá 33 ms do ảnh đến. Nếu không, chia *Tất cả ảnh* theo năm.
- [x] **0.4 HEIC trong Flatpak.** Giải mã một ảnh iPhone thật bằng `libheif` của runtime 26.08 và plugin trong `codecs-extra`.
  *Đạt khi* có ảnh đúng, hoặc biết chính xác thiếu gì.

**Xong khi** mục 3 và 4 của kế hoạch này được sửa theo số đo thật.

### Giai đoạn 1: `photo-viewer` tự chạy được

**Mục tiêu:** `photo-viewer ~/Pictures/2024` là một trình xem ảnh tốt bằng tay cầm, chưa cần Hub. Sản phẩm hiện tại không đổi.

- [x] **1.1 Tách `hub-picture`** từ `comic-reader`: `scale`, cắt dải, `Glide`.
  *Đạt khi* mọi test của `comic-reader` vẫn qua và ảnh chụp màn hình trước, sau giống nhau.
- [x] **1.2 Mở và giải mã.** JPEG, PNG, WebP; xoay theo EXIF; đổi màu theo hồ sơ ICC; làm sẵn ảnh kế và ảnh trước trên luồng riêng; giới hạn bộ nhớ.
  *Đạt khi* tám hướng xoay đều đúng; ảnh Display P3 ra đúng màu; ảnh đã làm sẵn hiện ngay ở khung hình kế tiếp; ảnh 12 MP chưa làm sẵn hiện dưới 300 ms; ảnh 48 MP không làm chương trình vượt 700 MB RAM.
- [x] **1.3 Xem.** Chuyển ảnh, phóng và di chuyển mượt, chuột và bàn phím, tệp hỏng thì báo rồi đi tiếp được.
  *Đạt khi* bảng nút ở 4.5 chạy đúng, trừ A và X.
- [x] **1.4 Menu và thông tin.** Ngày, máy, ống kính, tốc độ, khẩu độ, ISO, kích thước; xoay tạm khi xem.
  *Đạt khi* không có chữ thừa, và dòng nào không có dữ liệu thì không hiện.
- [x] **1.5 `photo-viewer thumbnails`.** Theo 4.3: yêu cầu mới thay yêu cầu cũ, ghi tệp nguyên tử.
  *Đạt khi* 24 ảnh 12 MP xong dưới 2 giây trên máy này.
- [x] **1.6 Thử không cần người.** `PHOTO_VIEWER_NAV`, `_SNAPSHOT`, `_SIZE` như các chương trình kia.

**Xong khi** xem hết bộ ảnh mẫu bằng tay cầm giả (`pad-test`) trong máy ảo mà không lỗi.

### Giai đoạn 2: Photos trong Credenza

**Mục tiêu:** từ Home đến một ảnh bất kỳ chỉ bằng tay cầm, và quay về đúng chỗ. Đây là bản đầu tiên dùng được.

- [x] **2.1 Loại nội dung thứ năm trong lõi.** `ContentKind::Photo`, nhóm album, thứ tự, nhảy tháng, tìm theo album và ngày. Bộ lọc và menu bỏ những gì ảnh không có: thể loại, đánh giá, đã xem.
  *Đạt khi* `ItemId` của bốn loại cũ không đổi, có test.
- [x] **2.2 Quét và nhớ.** `photos.rs`, EXIF nền (`kamadak-exif`), bảng mới trong `hub-store`, `FileSystem` cho biết ngày sửa và kích thước.
  *Đạt khi* với 20.000 ảnh, Home hiện chậm thêm không quá 0,3 s, và lần mở thứ hai không đọc EXIF nào.
  *Đo trong máy ảo:* không có ảnh 0,80–0,84 s; 20.000 ảnh lần đầu 1,13 s, các lần sau 0,83 s và không đọc EXIF nào. EXIF của cả 20.000 ảnh đọc xong sau 2,8 s ở nền; mỗi đợt 5.000 ảnh giữ giao diện 50–80 ms, chỉ ở lần đầu.
- [x] **2.3 Ảnh thu nhỏ khi cần**, theo 4.3.
  *Đạt khi* màn hình đầu tiên đủ ảnh dưới 2 giây ở lần đầu, và cuộn vẫn đạt mức của 0.3.
  *Đo trong máy ảo:* 31–34 ảnh 12 MP của màn hình đầu xong sau 0,8–1,1 s. Trong lưới 20.000 ảnh, nhận ảnh đến mất nhiều nhất 10 ms.
- [x] **2.4 Theme `gallery`.** Ảnh lấp đầy ô vuông, không có chữ dưới từng ảnh, album có tên. Các theme cũ của người dùng vẫn chạy.
  *Đạt khi* theme hỏng thì về theme mặc định, và `credenza theme new --content photos` chạy được.
- [x] **2.5 Mở và quay về**, theo 4.4. Nhạc nền không ngắt.
  *Đạt khi* mở từ album, bộ sưu tập, tìm kiếm và yêu thích đều đi đúng thứ tự, và về đúng ảnh vừa xem.
- [x] **2.6 Cài đặt và dòng lệnh.** Thư mục ảnh, nhạc nền của tab, tên trong `config.rs`, `credenza play <ảnh>`, thư mục `Photos` cho Captures.
  *Đạt khi* dữ liệu của bản hiện tại mở được mà không mất gì.
- [x] **2.7 Đóng gói.** Flatpak, RPM, image, `scripts/console.sh`, `scripts/vm`.
  *Đạt khi* bản Flatpak dựng xong mở được ảnh.
  *Đã thử:* Flatpak trong máy ảo, trên một desktop nhỏ. Gói RPM dựng xong, có đủ chương trình. Bản image chưa dựng lại.
- [x] **2.8 Tài liệu.** AGENT.md, ADR-0114 (loại thứ năm và `photo-viewer`), ADR-0115 (nhớ ngày chụp, ảnh thu nhỏ khi cần), `wiki/Photos.md` và các trang có nói tới bốn loại, hai README.
  *Đạt khi* `scripts/check-wiki.py` không báo lỗi.

**Xong khi** trong máy ảo: mở Hub → Photos → album → ảnh → phóng → về đúng ô, ở cả hai chế độ, và bốn loại cũ vẫn chạy như trước.

### Giai đoạn 3: hay trên TV

**Mục tiêu:** chiếu ảnh chuyến đi kèm nhạc cho cả nhà xem, không phải chạm vào gì.

- [x] **3.1 Trình chiếu.** Thời gian mỗi ảnh, thứ tự hoặc trộn, lặp, mờ dần và phóng chậm. Màn hình không tắt: hiện Hub chỉ giữ sáng cho game và video (`handoff/around.rs`), nên phải thêm.
  *Đạt khi* chạy 30 phút không khựng, và RAM không tăng dần.
  *Đo được* trong máy ảo, vẽ bằng CPU: 30 phút, 3 giây một ảnh, trộn, `photo-viewer` dao động 530–605 MB và không tăng dần. `hub-desktop` tăng 110 MB trong năm phút đầu, khi ảnh nhỏ của cả thư viện vào bộ đệm, rồi đứng yên. Chưa đo được số khung hình bị rơi.
- [x] **3.2 Bắt đầu từ Hub.** *Slideshow* trong menu của album, bộ sưu tập và yêu thích.
  *Đạt khi* từ Home đến lúc ảnh chạy kèm nhạc không quá năm lần bấm.
  *Đo được* đúng năm: LB ba lần, Select, A, với nhạc nền của tab Photos.
- [x] **3.3 Yêu thích khi đang xem**, hai chiều với Hub.
  *Đạt khi* bấm X rồi về Hub thì ảnh đã có trong *Favorites*, và khởi động lại vẫn còn.
- [x] **3.4 HEIC và AVIF** bằng `libheif` (`libheif-rs`), theo kết quả 0.4: xoay theo tệp, rồi mới theo EXIF. Nơi không giải mã được HEVC thì không liệt kê ảnh đó, và cài đặt nói một dòng.
  *Đạt khi* ảnh iPhone hiện đúng màu, đúng chiều trong Flatpak. Bản image chờ quyết định về H.265 của bạn.
  *Đã thử* trong Flatpak với ảnh của iPhone 7, iPhone 15 Pro và một ảnh AVIF: đúng chiều, màu tự nhiên khi nhìn bằng mắt, ảnh nhỏ cũng vậy. RPM chưa thử.
- [x] **3.5 Trang trí và overlay.** Ảnh trong một khung, màu xung quanh lấy từ ảnh.
  *Đạt khi* đổi chế độ khi đang chiếu mà không mất vị trí.

**Xong khi** chiếu một album 100 ảnh kèm nhạc, mở overlay, đổi bài, quay lại, không lỗi.

### Giai đoạn 4: video trong album

**Mục tiêu:** album từ điện thoại hiện đủ, cả ảnh lẫn clip.

- [x] **4.1 Viết thiết kế trước** vào kế hoạch này (4.7): clip là mục loại gì, và trình chiếu làm gì khi gặp clip. mpv vẫn là chương trình phát, do Hub mở.
- [x] **4.2 Hiện clip trong album**, có dấu riêng, bìa do mpv làm như Hub đang làm cho video.
  *Đã thử* trong máy ảo, toàn màn hình và trang trí: phát từ Hub và từ trình xem, thoát giữa chừng, trình chiếu hai vòng, trộn, overlay, nhạc nền và `music-player` nhường tiếng rồi chạy tiếp. Giữa trình xem và mpv, màn hình mở của Hub hiện 0,5–1 s.
- [x] **4.3 Live Photo:** ảnh và clip cùng tên chỉ hiện một ô.

**Xong khi** một thư mục chép thẳng từ điện thoại hiện đúng thứ tự thời gian, và clip phát được.

### Giai đoạn 5: màn hình chờ (tuỳ chọn, hỏi lại trước khi làm)

**Mục tiêu:** Hub để không thì TV thành khung ảnh.

- [x] **5.1** Sau số phút người dùng chọn, chiếu bộ sưu tập họ chọn. Mặc định tắt.
- [x] **5.2** Bấm nút nào cũng về đúng chỗ cũ, và nút đó không làm gì khác.
  *Đã thử* trong máy ảo: giữ A 3 giây, B, Start, Select, Guide, hướng lên, Enter, Shift, chuột. Lần nào màn hình của Hub cũng trùng từng điểm ảnh với lúc trước.

**Xong khi** không bao giờ hiện lên khi đang có game, video, hay ảnh người dùng đã ẩn.

*Đã thử* trong máy ảo, đặt 1 phút: không hiện khi đang mở video, game, game có overlay, truyện, ảnh, cửa sổ nhạc, và khi đang ở cửa sổ khác của desktop. Ảnh và album đã ẩn được kiểm bằng test. *Chưa rõ:* ở bản thử đầu có một lần quá 3 phút mà không hiện; nguyên nhân chưa tìm ra. Diễn lại đúng thao tác đó và mọi lượt chờ đủ giờ sau đó đều hiện. Bản cuối không còn tính nút đang giữ là đang dùng, vì nghi có nút bị kẹt, nhưng 67 lượt thử riêng không thấy nút nào kẹt.

## 6. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| Ảnh riêng tư hiện trên TV ngay sau khi cập nhật | Không tự thêm kệ ảnh vào Home; ẩn được album; ghi rõ trong ghi chú phát hành |
| Theme thứ năm làm khởi động chậm | Đo ở 0.2 trước khi làm |
| Ổ HDD, ổ mạng: đọc EXIF rất lâu | Chạy nền, có ngày tạm để dùng ngay, lưu dần để lần sau làm tiếp |
| Ảnh độc hại hoặc quá lớn | Giải mã ngoài Hub, có giới hạn kích thước; tệp hỏng không dừng cả lượt |
| Ảnh thu nhỏ chiếm chỗ | Một cỡ duy nhất, xoá tệp thừa |
| Sửa `comic-reader` khi tách `hub-picture` | Tách thành commit riêng, không đổi hành vi |
| Bản Hub cũ không mở được dữ liệu mới | Như mọi lần đổi schema; ghi trong ghi chú phát hành |

## 7. Cần người thử

Tôi không tự kiểm chứng được những điều này: tay cầm thật và TV thật, ảnh thật từ điện thoại của bạn, máy yếu, ổ HDD và ổ mạng, màu trên màn hình thật.
