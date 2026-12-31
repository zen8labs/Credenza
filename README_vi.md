<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo/lockup-dark.svg">
  <img src="./assets/logo/lockup-light.svg" alt="Credenza" height="88">
</picture>

**Frontend mã nguồn mở cho game, phim, nhạc, truyện tranh và ảnh trên TV, dành cho Linux**

[![CI](https://github.com/zen8labs/Credenza/actions/workflows/ci.yml/badge.svg)](https://github.com/zen8labs/Credenza/actions/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/license-GPLv3-blue.svg)](./LICENSE)
![Platform: Linux x86-64](https://img.shields.io/badge/platform-Linux%20x86--64-lightgrey.svg)

[Video demo](https://youtu.be/51VVQfnSZNw) · [Cài đặt](#cài-đặt) · [Tài liệu](https://github.com/zen8labs/Credenza/wiki) · [Báo lỗi](https://github.com/zen8labs/Credenza/issues) · [English](./README.md)

<a href="https://youtu.be/51VVQfnSZNw"><img src="./assets/demo.webp" alt="Credenza trong 46 giây: thư viện, game, nhạc và trình duyệt mở ngay trên game"></a>

</div>

Credenza biến một chiếc PC Linux thành máy giải trí cho mọi nội dung bạn có. Phần mềm quét các thư mục thành một thư viện duy nhất, duyệt bằng tay cầm, và mở từng nội dung bằng trình phát chuyên dụng: RetroArch và các giả lập độc lập, mpv, cùng trình nghe nhạc, trình đọc truyện và trình xem ảnh của riêng dự án.

Nếu bạn đang dùng EmulationStation để chơi game và Kodi cho phần còn lại, Credenza gộp cả hai vào một giao diện.

## Tính năng

- **38 hệ máy, cấu hình sẵn.** Đi kèm RetroArch với 28 core. Flycast, PCSX2, PPSSPP, RPCS3 và xemu được tải về và thiết lập ngay lần chạy đầu.
- **Game PC.** Thêm bất kỳ chương trình Linux nào vào cạnh các ROM.
- **Đọc metadata có sẵn.** `.nfo` của Kodi, `gamelist.xml` của EmulationStation, `ComicInfo.xml`, tag nhạc và lời bài hát `.lrc`. Tuỳ chọn tải thêm từ TMDB, TVmaze, MusicBrainz, RAWG, Comic Vine và libretro.
- **Theme.** Có sẵn 13 theme, viết bằng [Slint](https://slint.dev), sửa file là thấy ngay.
- **Chế độ trang trí.** Game trên chiếc TV với vỏ hộp và tay cầm gốc bên cạnh, hoặc trên chính máy cầm tay, nút sáng lên khi bạn bấm; ánh sáng nền quanh video, đĩa than quay cùng lời bài hát chạy theo nhạc.
- **Overlay trong game.** Điều khiển nhạc và trình duyệt web ngay trên nội dung đang chạy.
- **Chụp và quay màn hình.** Ảnh và video H.264, bấm từ tay cầm, không cần OBS.
- **Tự động hoá.** [Dòng lệnh](https://github.com/zen8labs/Credenza/wiki/Command-Line) để mở nội dung, xem trạng thái và cấu hình mọi thứ.

<table>
  <tr>
    <td><img src="./wiki/images/consoles.webp" alt="Các hệ máy ở màn hình chính"></td>
    <td><img src="./wiki/images/game.webp" alt="Game NES trong chế độ trang trí"></td>
  </tr>
  <tr>
    <td><img src="./wiki/images/music.webp" alt="Trình nghe nhạc với lời bài hát"></td>
    <td><img src="./wiki/images/comic.webp" alt="Trình đọc truyện"></td>
  </tr>
</table>

## Cài đặt

> [!NOTE]
> Credenza đang ở giai đoạn đầu và chưa có [bản phát hành](https://github.com/zen8labs/Credenza/releases) ổn định, chỉ có bản canary dựng từ `main` mới nhất.

### Canary

Cho PC đang chạy Linux có desktop. Yêu cầu `flatpak`.

```sh
curl -LO https://github.com/zen8labs/Credenza/releases/download/canary/credenza-canary-x86_64.flatpak
flatpak install --user --or-update credenza-canary-x86_64.flatpak
flatpak run io.github.magiskboy.Credenza
```

### Từ mã nguồn

```sh
git clone https://github.com/zen8labs/Credenza.git && cd Credenza
```

#### Flatpak

Cho PC đang chạy Linux có desktop. Yêu cầu `flatpak` và `make`.

```sh
make flatpak
flatpak install --user target/flatpak/credenza-*.flatpak
flatpak run io.github.magiskboy.Credenza
```

#### Image khởi động

Cho máy chuyên dùng với TV: hệ thống tối giản từ các gói của Fedora, bật lên là vào thẳng Credenza, cập nhật nguyên khối và quay lại được bản cũ. Để dựng cần `podman`, `make` và [rustup](https://rustup.rs); để chạy cần máy UEFI có đồ hoạ Intel hoặc AMD và ổ đĩa 16 GB.

```sh
make image    # target/image/credenza-<phiên bản>-x86_64.img.xz
```

Ghi vào ổ đĩa bằng [balenaEtcher](https://etcher.balena.io) hoặc Rufus. **Thao tác này xoá toàn bộ ổ đĩa đích.** Xem [hướng dẫn chi tiết](https://github.com/zen8labs/Credenza/wiki/Bootable-Image).

### File BIOS

Một số hệ máy cần BIOS trích từ máy của chính bạn. Đặt file vào thư mục ROM, Credenza sẽ tự tìm. Dự án không kèm game hay file BIOS nào.

## Tài liệu

Toàn bộ hướng dẫn nằm trong [wiki](https://github.com/zen8labs/Credenza/wiki), hiện chỉ có tiếng Anh.

| | |
|---|---|
| Bắt đầu | [Bắt đầu nhanh](https://github.com/zen8labs/Credenza/wiki/Quick-Start) · [Thêm nội dung](https://github.com/zen8labs/Credenza/wiki/Adding-Your-Content) · [Điều khiển](https://github.com/zen8labs/Credenza/wiki/Controls) |
| Game | [Hệ máy hỗ trợ](https://github.com/zen8labs/Credenza/wiki/Supported-Systems) · [File BIOS](https://github.com/zen8labs/Credenza/wiki/BIOS-Files) · [Giả lập và cài đặt](https://github.com/zen8labs/Credenza/wiki/Emulators-and-Settings) · [Game PC](https://github.com/zen8labs/Credenza/wiki/PC-Games) |
| Nội dung khác | [Video](https://github.com/zen8labs/Credenza/wiki/Video) · [Nhạc](https://github.com/zen8labs/Credenza/wiki/Music) · [Truyện](https://github.com/zen8labs/Credenza/wiki/Comics) · [Ảnh](https://github.com/zen8labs/Credenza/wiki/Photos) |
| Tuỳ chỉnh | [Bộ sưu tập và metadata](https://github.com/zen8labs/Credenza/wiki/Collections-and-Metadata) · [Theme](https://github.com/zen8labs/Credenza/wiki/Themes) · [Tự làm theme](https://github.com/zen8labs/Credenza/wiki/Making-a-Theme) |
| Nâng cao | [Dòng lệnh](https://github.com/zen8labs/Credenza/wiki/Command-Line) · [Image khởi động](https://github.com/zen8labs/Credenza/wiki/Bootable-Image) |
| Trợ giúp | [Xử lý sự cố](https://github.com/zen8labs/Credenza/wiki/Troubleshooting) · [Hỏi đáp](https://github.com/zen8labs/Credenza/wiki/FAQ) |

## Dựng từ mã nguồn

```sh
make retroarch    # một lần, tải khoảng 300 MB
make run          # dựng và chạy trong cửa sổ
make check        # lint và kiểm thử
```

Thư viện cần cài và kiến trúc nằm trong [DEVELOPMENT.md](./DEVELOPMENT.md); gõ `make` để xem mọi lệnh.

## Đóng góp

Hoan nghênh báo lỗi và pull request. Hãy đọc [AGENT.md](./AGENT.md) trước: đó là các nguyên tắc thiết kế và quy ước, áp dụng cho cả người lẫn coding agent.

## Giấy phép

[GPL-3.0-only](./LICENSE). Các thành phần đi kèm giữ giấy phép riêng; một số core libretro không cho phép dùng thương mại.

<sub>Ảnh màn hình dùng nội dung tự do: phim mở của Blender Foundation (CC BY), Apotris của akouzoukos (GPL-3.0), "Cherry" của Josh Woodward (CC BY 4.0) và Pepper&Carrot của David Revoy (CC BY 4.0). Tên các hệ máy là nhãn hiệu của chủ sở hữu tương ứng, không liên quan tới dự án này.</sub>
