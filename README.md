<p align="center">
  <img src="assets/logo.png" alt="BreezeOS" width="180">
</p>

<h1 align="center">BreezeOS</h1>

<p align="center">
  <b>Giao diện kính mờ hiện đại cho Windows 11 — nhẹ, mượt và thuần bản địa (Native Rust).</b><br>
  Breeze Bar · Breeze Notch · Upper Bar · Quick Panel · Tìm kiếm nhanh · Scene · Tiện ích màn hình — chỉ khoảng ~15 MB RAM khi chạy nền.
</p>

<p align="center">
  <a href="https://github.com/thanhphong28/BreezeOS-win/releases"><img alt="Lượt tải" src="https://img.shields.io/github/downloads/thanhphong28/BreezeOS-win/total?label=l%C6%B0%E1%BB%A3t%20t%E1%BA%A3i&color=brightgreen"></a>
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11-0078D4?logo=windows11&logoColor=white">
  <img alt="Phiên bản" src="https://img.shields.io/badge/phi%C3%AAn%20b%E1%BA%A3n-1.4.1-0a84ff">
  <img alt="Rust" src="https://img.shields.io/badge/Vi%E1%BA%BFt%20b%E1%BA%B1ng-Rust-orange?logo=rust">
  <img alt="Ngôn ngữ" src="https://img.shields.io/badge/Ng%C3%B4n%20ng%E1%BB%AF-Ti%E1%BA%BFng%20Vi%E1%BB%87t%20%C2%B7%20English-purple">
  <img alt="Quyền riêng tư" src="https://img.shields.io/badge/thu%20th%E1%BA%ADp%20d%E1%BB%AF%20li%E1%BB%87u-kh%C3%B4ng-success">
</p>

<p align="center">
  <a href="https://github.com/thanhphong28/BreezeOS-win/releases">Tải xuống</a> ·
  <a href="#-giới-thiệu-breezeos">Giới thiệu</a> ·
  <a href="#-thiết-kế-mô-đun">Mô-đun</a> ·
  <a href="#-cài-đặt">Cài đặt</a> ·
  <a href="#-hướng-dẫn-sử-dụng">Hướng dẫn</a> ·
  <a href="#-quyền-riêng-tư">Quyền riêng tư</a> ·
  <a href="#-công-nghệ-cốt-lõi">Công nghệ</a> ·
  <a href="#-build-từ-mã-nguồn">Build</a>
</p>

> [!WARNING]
> **Phiên bản Truy cập sớm (Early Access).** BreezeOS đang được phát triển tích cực bởi **Nguyễn Thanh Phong (Breeze Boy)**. Một số chi tiết giao diện hoặc thiết lập có thể thay đổi giữa các bản cập nhật. Nếu gặp lỗi hoặc có ý tưởng đóng góp, hãy gửi tại trang [Issues](https://github.com/thanhphong28/BreezeOS-win/issues). BreezeOS hỗ trợ cập nhật tự động ngay trong ứng dụng (*Cài đặt → Chung → Giới thiệu*).

> [!IMPORTANT]
> **Tuyên bố miễn trừ trách nhiệm.** BreezeOS là dự án độc lập, **không liên kết, không được tài trợ hay chứng nhận bởi Apple Inc. hoặc Microsoft Corporation**. BreezeOS sử dụng hệ thống tên gọi riêng (*Breeze Bar, Breeze Notch, Upper Bar, Scene, Quick Search, Quick Panel, Crystal...*) và không chứa bất kỳ mã nguồn, biểu tượng, phông chữ hay tài nguyên độc quyền nào của bên thứ ba.

---

## ✨ Giới thiệu BreezeOS

**BreezeOS** khoác lên Windows 11 một không gian làm việc tinh gọn, hiện đại với chất liệu kính mờ (Frosted Glass & Crystal) cùng chuyển động đàn hồi mượt mà trên GPU:

- **Breeze Bar** — Thanh ứng dụng nổi với hiệu ứng phóng đại khi di chuột, xem trước cửa sổ trực tiếp (live preview), ngăn xếp Tải xuống và Thùng rác kính.
- **Breeze Notch & Viên nang (Capsule)** — Đảo thông tin tương tác ở cạnh trên màn hình (tùy chỉnh độc lập cả **chiều rộng** lẫn **chiều cao** theo ý thích): phát nhạc kèm lời bài hát đồng bộ thời gian thực, sóng nhạc & hiệu ứng cực quang theo bìa đĩa, theo dõi tiến trình tải xuống, kệ tệp kéo-thả, gửi tệp sang điện thoại qua mã QR, phiên tập trung (Pomodoro), công việc & lời nhắc, và nhắc lịch họp.
- **Upper Bar** — Thanh menu phía trên cùng tích hợp logo BreezeOS, thực đơn ứng dụng thông minh (File, Edit, View...), trạng thái Wi‑Fi, pin, Tìm kiếm nhanh, Quick Panel và đồng hồ với kích thước độc lập hoàn toàn.
- **Bảng điều khiển nhanh (Quick Panel)** — Trung tâm điều khiển dạng kính cho phép kéo-thả sắp xếp và nắm góc co giãn kích thước từng ô điều khiển.
- **Tìm kiếm nhanh (Quick Search)**, **Scene**, **Tổng quan (Overview)**, **Lưới ứng dụng (App Grid)** và **Tiện ích màn hình (Widgets)**.

Toàn bộ chương trình là một tệp thực thi thuần bản địa duy nhất viết bằng **Rust**: không Electron, không WebView, không dịch vụ chạy ngầm nặng nề, không yêu cầu tài khoản. Khi ở trạng thái nghỉ, BreezeOS chỉ tiêu thụ khoảng **15 MB RAM**.

<p align="center">
  <img src="assets/screenshots/desktop.png" alt="Màn hình BreezeOS với Breeze Bar, Upper Bar, Breeze Notch và Tiện ích màn hình" width="900">
</p>

### 🌟 Điểm nổi bật trên phiên bản 1.4.1

- **Cập nhật đồng bộ & khóa khớp phiên bản tự động**: Đồng bộ đầy đủ bản **1.4.0** (*Liquid Glass, bộ icon Sequoia/Tahoe, Cài đặt, Năng lượng, Trình bảo vệ màn hình, Giám sát hoạt động, Trung tâm thông báo, Ghi chú...*) và thêm kiểm tra đối chiếu bắt buộc giữa `Cargo.toml`, tệp thực thi `breezeos.exe` và tag phát hành trong quy trình đóng gói.

### 🌟 Điểm nổi bật trên phiên bản 1.3.1

- **Sửa lỗi nhấn vào trang xem trước trên Breeze Dock**: Di chuột vào ứng dụng đang mở nhiều cửa sổ trên Breeze Dock rồi nhấn vào đúng trang xem trước nào sẽ mở đúng trang đó như Windows gốc (khắc phục xung đột mã tin nhắn nội bộ).
- **Chỉ giữ Tiếng Anh & Tiếng Việt + chuẩn hóa `BreezeSearch`**: Xóa toàn bộ chuỗi ngôn ngữ Indonesia khỏi mã nguồn, dùng khóa Tiếng Anh gốc kèm bảng dịch Tiếng Việt đầy đủ và chuẩn hóa tên gọi **`BreezeSearch`**.
- **Mở bảng thông báo Windows chuẩn màn hình phụ qua UIA**: Kích hoạt trực tiếp nút đồng hồ `SystemTray.OmniButton` trên thanh tác vụ tương ứng của từng màn hình để Windows tự mở Trung tâm thông báo ngay trên màn hình vừa nhấn.
- **Khay ứng dụng chạy ngầm hỗ trợ menu chuột phải gốc của từng ứng dụng**: Mở trực tiếp khay tràn hệ thống của Windows ngay bên dưới nút `^` trên **Breeze Bar**, giữ nguyên biểu tượng trạng thái động và menu chuột phải riêng của từng ứng dụng (`0 MB` RAM tăng thêm).

### 🌟 Điểm nổi bật trên phiên bản 1.2.3

- **Đồng bộ tên gọi hệ sinh thái BreezeOS & mở bảng thông báo đúng màn hình**: Đổi tên thống nhất (**Breeze Dock**, **Breeze Bar**, **Breeze Scene**, **Breeze Search**, **Breeze Widget**) và ghim bảng thông báo Windows mở đúng màn hình vừa nhấn đồng hồ trên Breeze Bar.

### 🌟 Điểm nổi bật trên phiên bản 1.2.2

- **Khay ứng dụng chạy ngầm đồng bộ trên Upper Bar**: Thêm biểu tượng khay hệ thống `^` ở góc phải **Upper Bar** mở bảng kính mờ Liquid Glass hiển thị toàn bộ ứng dụng đang chạy ngầm (`~0 MB RAM` khi đóng), hỗ trợ nhấp trái để bật ứng dụng và chuột phải để mở menu thao tác nhanh (*Mở ứng dụng*, *Mở thư mục*, *Thoát*).
- **Mở bảng thông báo Windows đúng màn hình**: Nhấp vào ngày giờ trên Upper Bar ở màn hình nào sẽ mở bảng thông báo / lịch của Windows ở ngay trên màn hình đó.
- **Sửa vị trí con trỏ gõ chữ tìm kiếm**: Khắc phục lỗi vạch caret bị hở khoảng cách so với chữ đang nhập trong **Breeze Start**, **Tìm kiếm nhanh** và **Breeze Apps**.

- **Breeze Apps thế hệ mới — Chế độ Toàn màn hình chuẩn mượt macOS Launchpad & Khung nổi tùy chọn**:
  - Khung kính mờ phủ tràn viền 100% không đường viền trắng, giữ **Breeze Bar** nổi trong trẻo ở đáy, viên nang *Tìm kiếm ứng dụng* ở đỉnh, bộ dựng hình GPU giữ nguyên khung cảnh kèm chuyển trang lò xo `SpringScalarAnimation` 120Hz, kéo thả chuột 1:1 có độ đàn hồi biên, vuốt ngang 2 ngón Touchpad / lăn chuột siêu mượt và giải phóng sạch `~0 MB RAM` ngay khi đóng.
  - Thêm mục **Breeze Apps** riêng trong *Cài đặt* để tự do chuyển đổi giữa **Toàn màn hình** và **Khung nổi gọn**, đồng thời tinh chỉnh tốc độ hiệu ứng, kích thước biểu tượng và độ tối nền mờ.

- **Hoàn thiện Breeze Start chuẩn mượt macOS & Tab cài đặt riêng biệt**:
  - Đồng bộ hiện **Breeze Bar** cùng lúc mỗi khi mở **Breeze Start** (kể cả khi bấm phím `Win` trên ứng dụng toàn màn hình) và khóa tọa độ neo nổi chống đè/cắt vào Breeze Bar tuyệt đối trong mọi kịch bản chạm mép dưới.
  - Nâng cấp chuyển động lò xo phân tầng GPU DirectComposition (`390ms` bung lướt hai nhịp kèm hiệu ứng lướt trễ cho lưới ứng dụng mượt như macOS nhưng giữ nguyên `~0 MB RAM` khi đóng).
  - Bổ sung tab **Breeze Start** riêng ngay dưới **Breeze Bar** trong *Cài đặt* để bật/tắt menu, bật/tắt phím `Win`, chọn vị trí ngang (*Căn giữa* / *Theo nút Start*), chỉnh tốc độ hiệu ứng, kích thước menu và khoảng cách nổi trên Breeze Bar.

- **Menu Start đồng bộ của BreezeOS (Phong cách Linux hiện đại · Liquid Glass)**: Thay thế Start Menu mặc định thô cứng của Windows 11 bằng bảng phóng kính mờ 2 cột lấy cảm hứng từ KDE Plasma Kickoff & Cosmic Linux — tự động neo nổi cách đỉnh **Breeze Bar** một khoảng thoáng `14 dp` (không bao giờ đè hoặc bị cắt dưới thanh bar), tích hợp thanh tìm kiếm tức thì, 7 phân mục ứng dụng thông minh + thư mục nhanh, thanh hồ sơ & nút nguồn xác nhận trực tiếp, hỗ trợ phím `Win` độc lập, bật/tắt tùy ý trong *Cài đặt* và giải phóng sạch `~0 MB RAM` ngay khi đóng.

- **Tự động ẩn thông minh trên mọi màn hình khi chụp ảnh màn hình**: Khi chụp màn hình (Snipping Tool, `Win+Shift+S`, `PrtSc`, ZaloCap, ShareX, Lightshot...), mọi thanh đang bật chế độ **Thông minh** (**Upper Bar**, **Breeze Bar**, **Breeze Notch**) tự động ẩn tức thì và loại trừ khỏi khung chụp trên tất cả các màn hình đang mở ứng dụng phóng đại / toàn màn hình — kể cả ở màn hình phụ không đang lấy tiêu điểm.

- **Breeze Mascot thế hệ mới — *Chính Breeze Notch Là Gương Mặt Sống***: Biến toàn bộ viên nang đen tuyền của Breeze Notch thành gương mặt mascot cỡ lớn sắc nét (loại bỏ hoàn toàn nền phủ xanh và khung lồng nhỏ), kết hợp **6 dáng mắt lụa ngọc trai cỡ lớn** (Mochi tròn, mắt cười `◠`, sao 4 cánh Breeze `✦`, tim hồng san hô `♥`, mắt nheo tinh nghịch `◣ ◢`, mắt thư giãn `︶`), **5 dáng miệng biểu cảm** (`◡`, `ω`, `▽`, `o`, `～`), má hồng san hô, tia sao `✦` điểm xuyết ở thái dương cùng **hiệu ứng xoay mặt cầu 2.5D đuổi theo con trỏ chuột thời gian thực** ở 120Hz/240Hz DWM GPU.

- **Thẻ nhạc Đang phát tràn viền ảnh bìa HD trên Breeze Notch**: Ảnh bìa bài hát / MV nay phủ kín toàn bộ thẻ bên trái của tab *Đang phát* ở độ phân giải sắc nét (không bị cắt kép khung hình ngang), kết hợp lớp phủ điện ảnh giúp tên bài hát, ca sĩ, thanh tiến trình và cụm nút điều khiển nổi bật trực tiếp trên ảnh bìa.

- **Đồng bộ trực tiếp mọi thông báo Windows lên Breeze Notch**: Tự động hiển thị thông báo hệ thống & ứng dụng (Zalo, Messenger, trình duyệt, Phone Link, Snipping Tool...) dưới dạng thẻ nổi 3 tầng kèm biểu tượng ứng dụng thực ngay trên Breeze Notch; nhấp vào để mở nhanh ứng dụng hoặc Trung tâm thông báo, chuột phải để ẩn gọn.
- **Nhận diện sạc pin tức thì & hiệu ứng sạc Cực quang trên Upper Bar + Breeze Notch**: Đăng ký trực tiếp sự kiện nguồn điện Modern Standby (`RegisterPowerSettingNotification`), hiển thị tia sét sạc pin sắc nét trên **Upper Bar** và kích hoạt thẻ sạc pin thanh năng lượng động kèm hào quang xanh ngọc lục bảo trên **Breeze Notch** ngay khoảnh khắc cắm sạc.
- **Vuốt 2 ngón Touchpad chuyển tab mượt mà trên Breeze Notch**: Hỗ trợ đầy đủ cử chỉ vuốt ngang 2 ngón (`WM_MOUSEHWHEEL`) & cuộn dọc trên Precision Touchpad với bộ khử quán tính thông minh, hiệu ứng trượt ngang theo hướng tay và thanh chấm chỉ báo lướt mượt giữa 4 tab (*Đang phát · Kệ tệp tin · Phiên tập trung · Danh sách công việc*).
- **Ẩn triệt để popup độ sáng mặc định của Windows 11**: Chặn tức thì cửa sổ chỉ báo phần cứng `XamlExplorerHostIslandWindow` khi nhấn phím tăng/giảm độ sáng trên bàn phím để chỉ hiển thị duy nhất HUD kính góc trên phải của BreezeOS giống hệt âm lượng.
- **Thu nhỏ / mở lại cửa sổ chuẩn xác trên từng màn hình (Đa màn hình)**: Khi bật **Breeze Bar** ở tất cả màn hình, hiệu ứng thu nhỏ ứng dụng nay bay đúng vào biểu tượng trên thanh Breeze Bar của màn hình chứa ứng dụng hoặc thanh Breeze Bar vừa nhấp, thay vì chạy về màn hình chính.
- **Khắc phục triệt để lớp phủ bóng đổ cửa sổ khi mở ứng dụng từ thông báo**: Khử hoàn toàn sắc tối bên trong lòng cửa sổ của `BreezeOSShadow` và tự động đồng bộ hạ tầng Z-order khi các ứng dụng như Zalo dùng cờ `TOPMOST` tạm thời để bật lên từ thông báo.
- **Tách riêng ứng dụng Web / PWA & Microsoft Store khỏi trình duyệt**: Các ứng dụng cài đặt riêng chạy trên nền Edge / Chrome (như Facebook, YouTube, YouTube Music, Outlook PWA...) nay hiển thị độc lập trên **Breeze Bar**, **Upper Bar**, **Switcher (`Alt+Tab`)** và **Scene** với đúng biểu tượng và tên riêng giống Windows 11, hỗ trợ ghim/mở độc lập mà không bị gộp chung vào trình duyệt.
- **Tự động ẩn thông minh chuẩn xác khi `Alt+Tab` về ứng dụng toàn màn hình**: Lọc bỏ các cửa sổ trung gian của bộ chuyển tác vụ Windows 11 và đồng bộ trực tiếp cửa sổ tiền cảnh thực tế để **Breeze Bar**, **Upper Bar** và **Breeze Notch** tự ẩn ngay lập tức khi chuyển lại vào ứng dụng toàn màn hình hoặc phóng cực đại.
- **Real Liquid Glass (Kính lỏng quang học thời gian thực)**: Nâng cấp toàn diện chất liệu kính trên Breeze Bar, Quick Panel, Tìm kiếm nhanh, Tiện ích màn hình, thực đơn, xem trước cửa sổ và Breeze Notch với hiệu ứng khúc xạ lăng kính cong 3D (meniscus refraction), tán sắc quang phổ RGB ở viền kính và phản xạ vòm kép chạy trực tiếp trong DWM GPU mà gần như không tốn thêm RAM.
- **Tùy biến kích thước độc lập hoàn toàn**:
  - **Breeze Notch** cho phép chỉnh riêng **Chiều rộng (`60%–180%`)** và **Chiều cao (`70%–180%`)** theo đúng tỷ lệ mong muốn.
  - **Upper Bar** có thanh trượt **Kích thước Upper Bar (`70%–160%`)** hoàn toàn tách biệt, không còn bị thay đổi theo kích thước của Breeze Notch.
- **Hỗ trợ trọn vẹn Tiếng Việt & Tiếng Anh**: Chuyển đổi tức thì tại *Cài đặt → Chung → Ngôn ngữ*. Toàn bộ giao diện, lịch, thứ/ngày/tháng, phiên tập trung, menu Upper Bar và trang gửi tệp sang điện thoại đều được bản địa hóa tự nhiên.
- **Hỗ trợ đa màn hình thông minh**: Tùy chọn màn hình hiển thị riêng cho Breeze Bar, Upper Bar, Breeze Notch và Tiện ích (*Màn hình chính*, *Màn hình 1*, *Màn hình 2*...) với tỷ lệ DPI độc lập trên từng màn hình; tự động thu về màn hình chính khi rút cáp và khôi phục khi cắm lại.
- **Mẫu thiết lập (Presets) & Giao diện cộng đồng (`.breezetheme`)**: Đổi phong cách toàn diện chỉ với 1 cú nhấp (*Mặc định, Prism, Neon, Aurora, Stealth, Pixel*) hoặc nhập/xuất tệp giao diện `.breezetheme` an toàn.
- **Mô-đun Capsule tùy biến**: Tự chọn và sắp xếp các thông tin hiển thị khi Breeze Notch nghỉ (lời chào, đồng hồ, ngày tháng, pin, CPU/RAM, mạng Wi‑Fi, sự kiện lịch tiếp theo) theo chế độ luân phiên hoặc song song.
- **Phiên tập trung & Công việc nhanh**: Chu kỳ làm việc/nghỉ ngơi tự động ngay trên Breeze Notch, thống kê 7 ngày, và tạo nhanh công việc/nhắc nhở bằng phím tắt `Ctrl + Alt + N`.
- **Thao tác nhanh trên tệp & Bộ nhớ tạm nâng cao**: Kéo thả ảnh/tệp vào Breeze Notch để thu nhỏ ảnh 50%, đổi sang JPG/PNG hoặc nén ZIP ngay tại chỗ; lưu lịch sử bộ nhớ tạm kèm ảnh thu nhỏ, mã màu, ghim mục quan trọng, tạo mã QR và chấm màu màn hình.

<p align="center">
  <img src="assets/screenshots/visor-modules.png" alt="Mô-đun Capsule hiển thị song song đồng hồ và trạng thái CPU/RAM" width="440">
</p>

---

## 🧩 Thiết kế mô-đun

Mọi thành phần của BreezeOS đều hoạt động độc lập — bạn có thể bật chỉ những phần mình thích và tắt phần còn lại bất cứ lúc nào:

| Thành phần | Vị trí bật / tắt |
|---|---|
| **Thanh Breeze Bar** | *Cài đặt → Breeze Bar → Bật thanh Breeze Bar* |
| **Breeze Notch** | *Cài đặt → Breeze Notch → Bật Breeze Notch* |
| **Upper Bar** | *Cài đặt → Upper Bar → Bật Upper Bar* |
| **Tiện ích màn hình** | Nhấp chuột phải vào tiện ích → *Xóa tiện ích* |
| **Scene** | *Cài đặt → Scene* hoặc nút bật nhanh trong Quick Panel |
| **Góc màn hình** | *Cài đặt → Góc màn hình* (đặt từng góc thành *Không có*) |
| **Thanh tác vụ Windows** | *Cài đặt → Chung → Ẩn thanh tác vụ Windows* (tắt nếu muốn giữ Taskbar gốc) |
| **Hoạt ảnh cửa sổ** | *Cài đặt → Chung → Hoạt ảnh cửa sổ (thu nhỏ, đóng, mở)* |
| **Ứng dụng gần đây trên Breeze Bar** | *Cài đặt → Breeze Bar → Ứng dụng dùng gần đây* |

---

## 🚀 Cài đặt

> Yêu cầu **Windows 11** (build 22000 trở lên), 64‑bit (`x64`).

Tải bản phát hành mới nhất tại trang **[Releases](https://github.com/thanhphong28/BreezeOS-win/releases)**:

| Tệp tải về | Khuyên dùng cho |
|---|---|
| `BreezeOS-Setup-1.1.7.exe` | **Đa số người dùng.** Cài đặt theo tài khoản người dùng (không cần quyền Quản trị viên / Admin), tùy chọn tạo lối tắt Start Menu và khởi động cùng Windows, hỗ trợ tự động cập nhật và gỡ cài đặt sạch qua *Cài đặt Windows → Ứng dụng*. |
| `BreezeOS-1.1.7-win-x64.zip` | **Bản chạy ngay (Portable).** Giải nén vào bất kỳ thư mục nào và giữ `breezeos.exe`, `breezeos-guard.exe` cùng thư mục `fonts` nằm chung với nhau. |

### Cài đặt bằng bộ cài `.exe`

1. Chạy `BreezeOS-Setup-1.1.7.exe`.
2. Nếu Windows SmartScreen hiển thị cảnh báo ứng dụng chưa ký số thương mại, chọn **More info → Run anyway** (chỉ thực hiện với tệp tải trực tiếp từ kho lưu trữ chính thức này).
3. Chọn tùy chọn mong muốn (tạo lối tắt Start Menu, khởi động cùng Windows) và hoàn tất.

### Lưu ý về cảnh báo nhầm của phần mềm diệt virus (False Positive)

Một số trình quét heuristic có thể cảnh báo nhầm do tệp thực thi chưa có chứng chỉ EV Code Signing đắt đỏ và thực hiện các tác vụ đặc thù của một desktop shell (ẩn thanh Taskbar, bắt tổ hợp phím `Alt+Tab`, di chuyển cửa sổ khi bật Scene, đăng ký chạy khi đăng nhập). Toàn bộ mã nguồn đều công khai minh bạch tại kho lưu trữ này và hoàn toàn không có mã thu thập dữ liệu.

Để tự kiểm tra tính toàn vẹn của tệp cài đặt:

```powershell
Get-FileHash .\BreezeOS-Setup-1.1.7.exe -Algorithm SHA256
```

Đối chiếu kết quả với mã **SHA‑256** công bố trên trang Releases — hoặc bạn có thể tự biên dịch trực tiếp từ mã nguồn theo hướng dẫn bên dưới.

### Khởi chạy lần đầu & Gỡ cài đặt

- **Khởi chạy lần đầu**: Taskbar mặc định sẽ ẩn đi, thay bằng **Upper Bar**, **Breeze Notch** và **Breeze Bar**. Mở **Cài đặt** bằng cách nhấp chuột phải vào vùng trống trên Breeze Bar → **Cài đặt BreezeOS…**, nhấp trái vào biểu tượng BreezeOS dưới khay hệ thống (System Tray), hoặc mở từ menu logo BreezeOS trên Upper Bar.
- **Đổi ngôn ngữ**: Vào *Cài đặt → Chung → Ngôn ngữ* → chọn **Vietnamese** (Tiếng Việt) hoặc **English**.
- **Thoát an toàn**: Nhấp chuột phải vào vùng trống trên Breeze Bar hoặc nút Start → **Thoát BreezeOS**. Thanh Taskbar Windows sẽ tự động khôi phục ngay lập tức (kể cả khi tiến trình bị buộc dừng nhờ trình bảo vệ `breezeos-guard.exe`).
- **Gỡ cài đặt**: Gỡ từ *Windows Settings → Apps → Installed apps → BreezeOS* (với bản Setup) hoặc thoát ứng dụng rồi xóa thư mục (với bản Portable). Xóa thêm `%APPDATA%\BreezeOS` nếu muốn xóa sạch toàn bộ cấu hình cá nhân.

---

## 📖 Hướng dẫn sử dụng

<details open>
<summary><b>🎛 Thanh Breeze Bar</b></summary>

- **Mở & chuyển đổi ứng dụng**: Nhấp vào biểu tượng ứng dụng. Ứng dụng đang chạy có chấm sáng phía dưới; di chuột để phóng đại mượt mà và xem trước cửa sổ trực tiếp.
- **Ghim & sắp xếp**: Nhấp chuột phải → *Ghim vào Breeze Bar* / *Gỡ khỏi Breeze Bar*, hoặc kéo thả để đổi vị trí biểu tượng.
- **Thu nhỏ cửa sổ**: Hiệu ứng thu phễu (*Funnel*) hoặc thu phóng (*Thu phóng*) bay mượt vào Breeze Bar.
- **Tiện ích tích hợp**: Nút **Bắt đầu** mang biểu tượng BreezeOS, **Lưới ứng dụng**, **Ngăn xếp Tải xuống** và **Thùng rác** (nhấp chuột phải → *Dọn sạch Thùng rác*).
- **Biểu tượng tùy chỉnh**: Nhấp chuột phải vào bất kỳ biểu tượng nào → *Đổi biểu tượng…*.
- **Hành vi linh hoạt**: *Cố định*, *Đè lên*, hoặc *Thông minh* (tự ẩn khi cửa sổ chiếm chỗ) trong *Cài đặt → Breeze Bar*.
</details>

<details open>
<summary><b>🕳 Breeze Notch & Viên nang (Capsule)</b></summary>

Đảo kính tương tác nằm giữa cạnh trên màn hình. Có thể chuyển đổi giữa kiểu **Breeze Notch** (gắn liền cạnh trên) và **Viên nang / Capsule** (nổi độc lập), đồng thời tùy chỉnh riêng **Chiều rộng** và **Chiều cao** tại *Cài đặt → Breeze Notch*.

<p align="center">
  <img src="assets/screenshots/visor-capsule.png" alt="Breeze Notch ở hình dạng Viên nang nổi" width="480">
</p>

- **Tương tác**: Di chuột qua để hé mở, giữ trỏ chuột ~0,3 giây (hoặc nhấp chuột) để bung toàn bộ bảng Breeze Notch. Cuộn con lăn chuột để chuyển giữa các trang.
- **Khi phát nhạc**: Hiển thị bìa đĩa, thanh tua nhạc, sóng nhạc trực quan (*Cột, Phổ âm, Sóng, Chấm*), dải sáng cực quang theo màu album và **lời bài hát đồng bộ từng câu** (đọc tệp `.lrc` trong `%APPDATA%\BreezeOS\lyrics` hoặc tự tìm qua [LRCLIB](https://lrclib.net)).

<p align="center">
  <img src="assets/screenshots/notch-music-lyrics.png" alt="Breeze Notch hiển thị nhạc và lời bài hát khi ở trạng thái chờ" width="480">
</p>
<p align="center">
  <img src="assets/screenshots/notch-play.png" alt="Trang Phát nhạc trên Breeze Notch kèm lời bài hát" width="560">
</p>

- **Kệ tệp & Thao tác nhanh**: Kéo tệp thả lên Breeze Notch để chọn **Lưu vào Kệ tệp**, **Gửi sang điện thoại** (quét mã QR qua cùng mạng Wi‑Fi cho cả Android & iPhone mà không cần cài thêm app), **Sao chép tới…**, **Mở bằng…** hoặc xử lý ảnh / nén ZIP nhanh.

<p align="center">
  <img src="assets/screenshots/notch-drop-zones.png" alt="Các vùng thả tệp trên Breeze Notch" width="480">
</p>

- **Hẹn giờ, Lịch, Phiên tập trung & Công việc**: Tích hợp đồng hồ đếm ngược, sự kiện Lịch Windows (kèm nút **Tham gia** nhanh trước cuộc họp Meet/Zoom/Teams 10 phút), phiên tập trung Pomodoro và danh sách công việc (`Ctrl + Alt + N` để nhập nhanh như `15:30 họp nhóm`, `10m nghỉ mắt`).
</details>

<details open>
<summary><b>📋 Upper Bar</b></summary>

- **Kích thước độc lập**: Chỉnh trực tiếp **Kích thước Upper Bar** trong *Cài đặt → Upper Bar* mà không phụ thuộc vào kích thước của Breeze Notch.
- **Menu Logo BreezeOS**: Truy cập nhanh *Giới thiệu về PC này, Cài đặt hệ thống, Microsoft Store, Cài đặt BreezeOS, Lưới ứng dụng, Tổng quan, Buộc thoát, Ngủ, Khởi động lại, Tắt máy, Khóa màn hình, Đăng xuất*. Bạn cũng có thể đổi sang ảnh logo riêng trong *Cài đặt → Upper Bar → Logo Upper Bar*.
- **Menu ứng dụng đang mở**: Tự động hiển thị thanh menu thật của ứng dụng truyền thống hoặc bộ menu thông minh tương ứng cho trình duyệt, File Explorer, bộ Office, trình soạn thảo mã nguồn...
- **Cụm trạng thái bên phải**: Pin (tùy chọn phần trăm bên trong, bên ngoài hoặc ẩn), Wi‑Fi (xem cường độ sóng & kết nối nhanh mạng đã lưu), Tìm kiếm nhanh, Quick Panel và Đồng hồ.
</details>

<details open>
<summary><b>🎚 Bảng điều khiển nhanh (Quick Panel)</b></summary>

- Nhấp vào biểu tượng công tắc kép trên Upper Bar để mở.
- Bật/tắt nhanh **Wi‑Fi**, **Bluetooth** (kết nối tai nghe/loa chỉ với 1 cú nhấp), chỉnh **Độ sáng** (hỗ trợ cả màn hình rời qua DDC/CI hoặc làm dịu bằng phần mềm), **Âm lượng**, chọn thiết bị đầu ra âm thanh, Chế độ tối, Scene, Tổng quan, Chụp màn hình...

<p align="center">
  <img src="assets/screenshots/quick-panel.png" alt="Bảng điều khiển nhanh Quick Panel" width="320">
</p>

- **Chỉnh sửa điều khiển…**: Xóa bớt ô bằng nút **−**, kéo để đổi chỗ, nắm **tay cầm kính ở góc** để kéo giãn kích thước từng ô theo chiều ngang/dọc, hoặc thêm điều khiển mới từ thư viện.

<p align="center">
  <img src="assets/screenshots/quick-panel-edit.png" alt="Chế độ chỉnh sửa bố cục và kích thước ô trong Quick Panel" width="820">
</p>
</details>

<details open>
<summary><b>🧱 Tiện ích màn hình (Widgets)</b></summary>

- Mở thư viện từ *Cài đặt → Tiện ích → Thêm tiện ích* hoặc nhấp chuột phải vào tiện ích trên màn hình → *Chỉnh sửa tiện ích…*.
- Gồm: *Đồng hồ, Giờ thế giới, Hôm nay, Tháng, Đồng hồ số, Pin* và *Theo dõi hệ thống (CPU/RAM)* với hai chất liệu **Nguyên bản (Original)** hoặc **Pha lê (Crystal)** tự bắt dính theo lưới gọn gàng.

<p align="center">
  <img src="assets/screenshots/widgets-desktop.png" alt="Tiện ích chất liệu Nguyên bản" width="360">
  <img src="assets/screenshots/widgets-crystal.png" alt="Tiện ích chất liệu Pha lê" width="360">
</p>
</details>

<details>
<summary><b>🔍 Tìm kiếm nhanh (Quick Search), 🎬 Scene & 🪟 Tổng quan</b></summary>

- **Tìm kiếm nhanh (`Ctrl + Space`)**: Tìm **Ứng dụng**, **Tệp tin**, **Tác vụ** và **Bộ nhớ tạm** (chuyển nhanh bằng `Ctrl + 1…4`), tích hợp máy tính bỏ túi, tạo mã QR từ bộ nhớ tạm và chấm màu màn hình.

<p align="center">
  <img src="assets/screenshots/quick-search.png" alt="Tìm kiếm nhanh Quick Search" width="560">
</p>

- **Scene**: Biến các cửa sổ nền thành dải thẻ 3D nghiêng trực quan bên cạnh màn hình; nhấp để đưa cửa sổ ra sân khấu chính, `Shift + nhấp` để gom nhóm cửa sổ.
- **Tổng quan (`Ctrl + ↑`) & Lưới ứng dụng (`Ctrl + Shift + Space`)**: Quan sát toàn bộ cửa sổ đang mở cùng màn hình ảo hoặc duyệt kho ứng dụng theo danh mục.

<p align="center">
  <img src="assets/screenshots/apps.png" alt="Lưới ứng dụng App Grid" width="560">
</p>
</details>

### ⌨️ Bảng phím tắt mặc định

| Tổ hợp phím | Chức năng |
|---|---|
| `Ctrl` + `Space` | Mở Tìm kiếm nhanh (Quick Search) |
| `Ctrl` + `Shift` + `Space` | Mở Lưới ứng dụng (App Grid) |
| `Ctrl` + `1` … `4` | Chuyển thẻ trong Tìm kiếm nhanh: *Ứng dụng · Tệp tin · Tác vụ · Bộ nhớ tạm* |
| `Ctrl` + `Alt` + `N` | Thêm nhanh công việc hoặc lời nhắc trên Breeze Notch |
| `Ctrl` + `↑` | Mở Tổng quan cửa sổ (Overview) |
| `` Alt` + `` ` `` | Chuyển nhanh giữa các cửa sổ của cùng một ứng dụng |
| `Ctrl` + `Alt` + `H` / `M` / `Q` | Ẩn / Thu nhỏ / Thoát ứng dụng đang hoạt động |
| `Alt` + `Tab` | Bộ chuyển cửa sổ kính của BreezeOS (khi đang bật Scene) |
| `Esc` | Đóng lớp phủ hoặc hộp thoại đang mở |

---

## 🔒 Quyền riêng tư

**BreezeOS tuyệt đối không thu thập, lưu trữ từ xa hay gửi bất kỳ dữ liệu cá nhân nào của bạn.** Không telemetry, không analytics, không quảng cáo, không yêu cầu đăng nhập. Mọi cấu hình đều nằm cục bộ trong `%APPDATA%\BreezeOS`.

- **Lời bài hát trực tuyến**: Chỉ khi bài hát không có tệp `.lrc` cục bộ, BreezeOS mới truy vấn [LRCLIB](https://lrclib.net) bằng tên bài, nghệ sĩ, album và thời lượng (có thể tắt trong *Cài đặt → Breeze Notch*).
- **Kiểm tra bản cập nhật**: Định kỳ ~12 giờ/lần đọc siêu dữ liệu bản phát hành công khai qua CDN của kho `thanhphong28/BreezeOS-win` (có thể tắt trong *Cài đặt → Chung → Giới thiệu*), và luôn xác thực mã băm SHA‑256 trước khi chạy bộ cài.
- **Gửi sang điện thoại**: Chỉ khởi chạy máy chủ HTTP tạm thời trong **mạng LAN nội bộ** với đường dẫn ngẫu nhiên cho đúng các tệp bạn vừa thả vào, tự tắt khi bấm Hủy, sau 15 phút không hoạt động hoặc khi thoát BreezeOS.
- **Bộ nhớ tạm & bàn phím**: Lịch sử bộ nhớ tạm chỉ giữ trong RAM (chỉ những mục bạn chủ động ghim mới được lưu cục bộ); hook bàn phím chỉ dùng duy nhất để bắt `Alt+Tab` khi bật Scene, tuyệt đối không ghi lại phím gõ.

---

## 🛠 Công nghệ cốt lõi

- **[Rust](https://www.rust-lang.org)** — Toàn bộ ứng dụng được tổ chức thành 5 crate gọn nhẹ, an toàn bộ nhớ.
- **[windows‑rs](https://github.com/microsoft/windows-rs)** — Giao tiếp trực tiếp với hệ thống Win32 và WinRT API.
- **Windows.UI.Composition** — Kết xuất đồ họa kính mờ, hiệu ứng khúc xạ, đổ bóng và chuyển động lò xo trực tiếp trên GPU thông qua một thiết bị đồ họa dùng chung duy nhất.
- **Win32 / WinRT Platform APIs** — WASAPI, System Media Transport Controls, WLAN, Bluetooth, WIC, GDI & OLE Drag-and-Drop.
- **[Inno Setup](https://jrsoftware.org/isinfo.php)** — Đóng gói bộ cài đặt nhỏ gọn cho Windows.
- **Phông chữ đi kèm**: **[Inter](https://rsms.me/inter/)** (SIL Open Font License 1.1) kết hợp Segoe UI Variable dự phòng.

---

## 🏗 Build từ mã nguồn

<details>
<summary><b>Hướng dẫn chi tiết từng bước</b></summary>

### 1. Cài đặt công cụ biên dịch

1. Cài đặt **Rust** qua [rustup](https://rustup.rs) với MSVC toolchain:
   ```powershell
   rustup default stable-x86_64-pc-windows-msvc
   ```
2. Cài đặt **Visual Studio Build Tools** với gói **Desktop development with C++** (bao gồm `link.exe` và Windows 11 SDK).
3. Cài đặt **Git**.

### 2. Sao chép mã nguồn & biên dịch

```powershell
git clone https://github.com/thanhphong28/BreezeOS-win.git
cd BreezeOS-win
cargo build --release
.\target\release\breezeos.exe
```

Sau khi build xong, hai tệp `breezeos.exe` và `breezeos-guard.exe` sẽ nằm tại `target\release\`.

### 3. Chạy kiểm thử & đóng gói bộ cài

```powershell
cargo test --workspace

winget install JRSoftware.InnoSetup                            # chỉ cần cài một lần
powershell -File installer\build-installer.ps1 -Version 1.1.2
```

Kịch bản đóng gói sẽ tự động xóa đường dẫn cục bộ khỏi binary, kiểm tra quyền riêng tư trên tệp `.exe` và xuất ra `dist\BreezeOS-Setup-1.1.2.exe` cùng `dist\BreezeOS-1.1.2-win-x64.zip`.

### 4. Chạy thử nghiệm cô lập an toàn

```powershell
$env:NACRE_CONFIG_DIR = "$PWD\target\cfg-test"
.\target\release\breezeos.exe --keep-taskbar --exit-after 30
```

Các cờ dòng lệnh hữu ích: `--keep-taskbar`, `--no-dock`, `--no-island`, `--no-hud`, `--open-settings`, `--open-widgets`, `--exit-after <giây>`, `--add-app <đường_dẫn>`, `--set-icon <app|start|launchpad> <ảnh>`.

</details>

### Cấu trúc thư mục dự án

| Đường dẫn | Vai trò |
|---|---|
| `crates/core` | Logic thuần có kiểm thử đơn vị (unit tests): trạng thái Breeze Notch, lời bài hát, mã QR, bố cục Breeze Bar, tiện ích, cài đặt, đa ngôn ngữ (`En`/`Vi`), xử lý biểu tượng |
| `crates/platform` | Lớp giao tiếp Win32 / WinRT: quản lý cửa sổ, media, âm thanh, Wi‑Fi, Bluetooth, tải xuống, WIC, máy chủ gửi tệp nội bộ |
| `crates/ui` | Chất liệu kính mờ trên `Windows.UI.Composition`, thiết bị đồ họa dùng chung và chụp cửa sổ trực tiếp |
| `crates/app` | Ứng dụng chính `breezeos`: Breeze Bar, Breeze Notch, Upper Bar, Quick Panel, Quick Search, Scene, Widgets, Cài đặt |
| `crates/guard` | Tiến trình bảo vệ `breezeos-guard` tự động khôi phục Taskbar và các cửa sổ đã dịch chuyển nếu ứng dụng dừng đột ngột |
| `assets/` · `installer/` · `tools/` | Logo & phông chữ đi kèm, kịch bản đóng gói Inno Setup / phát hành GitHub Release và công cụ kiểm tra an toàn Taskbar |

---

## ⚙️ Cấu hình & Xử lý sự cố nhanh

Toàn bộ cấu hình được lưu dưới dạng văn bản thuần tại `%APPDATA%\BreezeOS\` (`settings.cfg`, `pins.txt`, `icons.txt`, `cc_layout.txt`, `widgets.txt`, `actions.txt`, `todo.txt`, `lyrics\` và `breezeos.log`).

- **Mất thanh Taskbar sau sự cố hiếm gặp**: Mở lại `breezeos.exe` rồi chọn *Thoát BreezeOS*, hoặc chạy `breezeos-guard.exe` để khôi phục ngay.
- **Điện thoại không mở được liên kết QR gửi tệp**: Đảm bảo máy tính và điện thoại kết nối **cùng một mạng Wi‑Fi**, đồng thời cho phép BreezeOS đi qua Windows Firewall ở mạng Riêng tư (*Private networks*).
- **Menu Wi‑Fi chỉ hiện các mạng đã lưu**: Windows yêu cầu cấp quyền *Vị trí (Location)* cho ứng dụng để quét danh sách Wi‑Fi xung quanh (BreezeOS không bao giờ đọc hay lưu vị trí của bạn).
- **Phím tắt không phản hồi**: Một phần mềm khác trên máy đang chiếm dụng tổ hợp phím đó (kiểm tra chi tiết trong `breezeos.log`).

---

## 👤 Tác giả & Giấy phép

- **Phát triển & Duy trì**: **Nguyễn Thanh Phong (Breeze Boy)** — [@thanhphong28](https://github.com/thanhphong28)
- **Kho mã nguồn chính thức**: [github.com/thanhphong28/BreezeOS-win](https://github.com/thanhphong28/BreezeOS-win)
- **Giấy phép**: Phát hành theo [PolyForm Noncommercial License 1.0.0](LICENSE.md) — cho phép sử dụng, nghiên cứu, tùy biến và chia sẻ cho các mục đích **phi thương mại**. Phông chữ **Inter** đi kèm thuộc bản quyền © The Inter Project Authors theo giấy phép SIL Open Font License 1.1 (`assets/fonts/Inter-LICENSE.txt`).

Copyright © 2026 Nguyễn Thanh Phong (Breeze Boy).
