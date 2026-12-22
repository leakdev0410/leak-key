# leak-key v0.1

Bộ gõ tiếng Việt **song ngữ không cần chuyển chế độ**, **không gạch chân**, viết bằng **Rust**, thiết kế theo nguyên tắc **Mặc định TẮT (Allowlist) + Dynamic Hook/Unhook** để không thêm độ trễ nào khi chơi game (hook bị gỡ hẳn ở app không nằm trong danh sách).

## Điểm nổi bật (v0.1)

1. **Mặc định TẮT — không chạy gì cho Game & App lạ:**
   - Khi cửa sổ đang focus **không nằm trong danh sách `auto_apps`** (mọi game, Terminal, IDE, phần mềm đồ họa...), `leak-key` **gỡ hoàn toàn `WH_KEYBOARD_LL` (`UnhookWindowsHookEx`)**.
   - Không chạy hook bàn phím, không gửi `SendInput`, không chạm Anti-Cheat.
   - Tự động gắn hook trở lại tức thì khi bạn chuyển sang Chrome, Edge, Discord, Zalo, Telegram, Word, Notepad... thông qua `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`, kèm một timer 350 ms kiểm tra cửa sổ đang focus (chi phí không đáng kể).

2. **Không gạch chân:**
   - Dùng `WH_KEYBOARD_LL` + `SendInput` diff tối thiểu (`VK_BACK` + `KEYEVENTF_UNICODE`) nên không có đường gạch chân composition như IME mặc định.

3. **Song ngữ thông minh (4 tầng Vietnamese-First):**
   - Mặc định dùng **Simple Telex** (chữ `w` đứng một mình không biến thành `ư`, giúp gõ `world`, `window`, `with`, `work` không bị nháy chữ). Hỗ trợ thêm **Telex** truyền thống và **VNI**.
   - **Bỏ dấu tự do:** phím dấu gõ ngay sau nguyên âm hay ở cuối từ đều được (`chuwa`/`chuaw` → `chưa`, `xuaan`/`xuana` → `xuân`, `ddeeuf`/`ddeuef` → `đều`).
   - **Nhận diện theo từ:** khoảng 1.200 từ mà phím Telex trùng với tiếng Anh được xếp sẵn theo mức độ phổ biến: luôn là tiếng Anh (`of`, `here`, `more`, `room`, `things`), tiếng Anh trừ khi đang trong câu Việt (`now`, `as`/`á`), tiếng Việt trừ khi đang trong câu Anh (`max`/`mã`), và gần như luôn là tiếng Việt (`sex`/`sẽ`, `car`/`cả` — vẫn đúng sau từ mượn: `team sẽ làm`, `app cả nhà dùng`).
   - **Tự sửa từ mở đầu:** `This ` hiện là `Thí `, nhưng gõ tiếp `is` thì cả hai thành `This is`.
   - **Không làm hỏng tiếng Việt:** Từ trùng mặt chữ (`sẽ`/`sex`, `thí`/`this`, `cả`/`car`, `mã`/`max`, `tô`/`too`, `mĩ`/`mix`, `bõ`/`box`, `ú`/`us`) mặc định ưu tiên tiếng Việt; phân biệt từ tiếng Việt không dấu (`xe`, `ngon`, `xanh`, `trong`) với từ tiếng Anh (`bug`, `git`, `safe`, `deploy`) để chỉ chuyển về tiếng Anh khi đứng trong ngữ cảnh tiếng Anh.
   - Bảo vệ token code/URL/đường dẫn (`https://...`, `C:\Users\...`, `snake_case`, `camelCase`) và hỗ trợ danh sách ngoại lệ cá nhân (`always_vietnamese` / `always_english`).

## Phím tắt & Bảng điều khiển Native

- **100% Native Rust UI (`tiny-skia` + GDI ClearType + Windows 11 DWM)**: Không dùng trình duyệt, không WebView2, không mở port nội bộ; đóng gói duy nhất thành 1 file `leak-key.exe` (~1 MB) và tốn **0 MB** RAM giao diện khi đóng.
- **Chuột trái biểu tượng khay hệ thống (`V` / `E`)** hoặc chuột phải chọn **"Mở bảng điều khiển"** (hoặc chạy `.\target\release\leak-key.exe --ui`) để mở cửa sổ cài đặt nhỏ gọn phong cách `leak-design`.
- **`Right Shift` (nhấn nhả đơn)**: Lật nhanh từ vừa gõ giữa tiếng Việt và tiếng Anh gốc (`sẽ` ⇄ `sex`, `cả` ⇄ `car`, `rút` ⇄ `rust`).
- **Không có phím tắt toàn cục nào khác.** Bật/tắt tiếng Việt cho app đang mở ("phiên này") và ghim app vào danh sách tự bật đều làm bằng nút trong bảng điều khiển hoặc mục trong menu khay. Bảng điều khiển luôn tác động lên app bạn vừa dùng trước đó, không phải chính cửa sổ cài đặt.
- Chuột phải vào biểu tượng **`V` / `E`** ở khay hệ thống (System Tray) để đổi nhanh kiểu gõ, quy tắc bỏ dấu, chế độ mặc định, hoặc mở `config.toml`.

## Quy tắc xử lý ký tự đặc biệt

- Từ đã có dấu đứng sát `:` hoặc `-` được giữ nguyên dấu: `Vis duj:` → `Ví dụ:`, `tieengs-vieetj` → `tiếng-việt`.
- Token chưa có dấu (`https://...`, `C:\...`, `rust-lang`, `user_name`, `a@b.com`) và mọi từ đứng sát `_`, `/`, `\`, `@` được giữ nguyên chữ ASCII.
- Một số từ tiếng Anh ngắn đứng đầu câu và sát `-` (ví dụ `max-width`) có thể bị đổi thành `mã-width`. Nhấn `Right Shift` để lật lại.
- `Right Shift` chỉ lật được từ vừa gõ xong cùng dấu cách hoặc dấu câu ngay sau nó. Gõ thêm ký tự phân cách thì không lật nữa.

- Viết tắt và giá tiền: `ddc` → `đc`, `DDHQG` → `ĐHQG`, `5000dd` → `5000đ`. `DDR`, `DDL`, `DDS`, `DDP` và `dd/mm` giữ nguyên.
- Gõ đôi phím dấu để lấy chữ tiếng Anh: `thiss` → `this`, `carr` → `car`.
- `Enter` và `Tab` chốt từ cuối giống dấu cách, nên tin nhắn kết thúc bằng `of` hay `user` không bị gửi đi thành `ò`, `uẻ`.

## Cấu hình

File cấu hình tự động tạo tại:
`%APPDATA%\leak-key\config.toml`

Các tùy chọn chính:
- `default_policy`: `"off"` (mặc định, 0ms cho game), `"bilingual"`, hoặc `"vietnamese"`
- `input_method`: `"simple_telex"`, `"telex"`, hoặc `"vni"`
- `tone_rule`: `"modern"` (kiểu mới: dấu trên nguyên âm đầu — `hòa`, `thủy`, `khỏe`; **mặc định**) hoặc `"classic"` (kiểu cũ: dấu trên nguyên âm thứ hai — `hoà`, `thuỷ`, `khoẻ`)
- `auto_apps`: danh sách các `.exe` tự động bật song ngữ

## Độ trễ (đo thực tế)

Đo thời gian CPU engine xử lý mỗi phím, bản release, khoảng 0,7–1 triệu phím mỗi kịch bản (máy dev, đồng hồ độ phân giải 0,1 µs):

| Trường hợp | Trung bình | P99 |
|---|---|---|
| App không bật tiếng Việt | 0 (hook bị gỡ) | 0 |
| Tiếng Việt (Telex) | 0,28 µs | 0,6 µs |
| Song ngữ Việt–Anh | 0,26 µs | 0,6 µs |
| Tiếng Anh trong app đã bật | 0,22 µs | 0,6 µs |
| Code / URL / đường dẫn | 0,15 µs | 0,4 µs |
| Lệnh Win32 hook gọi mỗi phím (`GetAsyncKeyState`...) | 1,45 µs | 22,5 µs |

Tổng khoảng 1,7 µs mỗi phím. **Chưa đo:** độ trễ hệ điều hành chuyển phím vào hook, thời gian `SendInput` gửi lại chữ, độ trễ vẽ chữ của app đích, và chi phí hook chuột. Hook bỏ qua phím giả lập nên chưa có cách đo tự động trọn vòng.

## Giới hạn đã biết

- Với bố cục bàn phím không phải US, phím ra ký tự không phải ASCII (ví dụ `é` trên AZERTY) không đi qua bộ gõ.
- Từ tiếng Anh có thể hiện dấu trong lúc đang gõ (`user` → `uẻ`) và chỉ trở lại đúng khi gõ xong từ. Nếu gửi tin bằng cách bấm chuột thì từ cuối chưa được chốt.
- Khi bật "sửa autocomplete" (chỉ dùng cho trình duyệt, Excel và app lạ; Word, terminal, Discord, Zalo, Telegram, Slack, Notepad, Notion, Obsidian được bỏ qua), mỗi lần viết lại chữ có chèn rồi xóa một ký tự U+202F. Nếu ô nhập đã đầy giới hạn độ dài, ký tự này không chèn được và có thể mất một ký tự thật. Tắt bằng `fix_autocomplete = false`.
- Nếu Windows tự gỡ hook vì xử lý quá lâu, app chỉ gắn lại hook khi bạn chuyển app hoặc đổi màn hình.
- `config.toml` có lỗi cú pháp thì app dùng cấu hình mặc định và giữ bản gốc ở `config.toml.bak`.
- Bản build chưa ký số nên có thể bị SmartScreen hoặc antivirus cảnh báo.
- Script `build-release.ps1` cần chạy bằng PowerShell 7 (`pwsh`); trên Windows PowerShell 5.1 stderr của cargo bị coi là lỗi. Script dùng `--offline`, nên cần tải sẵn các crate.

## Cài đặt & Đóng gói (Start Menu + Tự khởi động)

- **Cách nhanh nhất:** Chạy `.\dist\leak-key-setup.exe` (file cài đặt độc lập duy nhất, đã nhúng sẵn `leak-key.exe` và icon đa độ phân giải).
  - Cài vào `%LOCALAPPDATA%\Programs\leak-key` (không cần UAC).
  - Tự động thêm lối tắt vào **Windows Start Menu** (tìm được ngay trong Windows Search), bật **Khởi động cùng Windows**, và đăng ký trong **Windows Settings → Apps** để gỡ cài đặt sạch sẽ.
- Có thể bật/tắt **Khởi động cùng Windows** bất kỳ lúc nào ngay trong **Bảng điều khiển** hoặc menu chuột phải System Tray.

## Build & Kiểm tra

```powershell
# Đóng gói toàn bộ icon + leak-key.exe + leak-key-setup.exe vào thư mục dist\
.\scripts\build-release.ps1

# Chạy toàn bộ unit test
cargo test --workspace --offline

# Kiểm tra nhanh bộ gõ qua CLI và đo benchmark
.\dist\leak-key-cli.exe --test "minhf ddang fix bug server bawngf rust"
.\dist\leak-key-cli.exe --bench
```

## Giấy phép

Dự án được phát hành theo giấy phép [MIT](LICENSE).
