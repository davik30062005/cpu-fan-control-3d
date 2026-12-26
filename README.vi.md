English: [README.md](README.md) | Tiếng Việt

# CPU Fan Control 3D

Chương trình Windows để xem nhiệt độ máy tính và có thể đổi tốc độ quạt tản nhiệt CPU. Gồm hai phần:

- **fand.exe**: chương trình chạy ngầm. Phải chạy với quyền quản trị (administrator). Nó đọc nhiệt độ (CPU, card đồ họa, main, RAM) và chỉnh tốc độ quạt CPU trên các chip mà nó biết.
- **fanui.exe**: cửa sổ. Nó hiện hình main 3D, nhiệt độ, các chế độ quạt và đường quạt tùy chỉnh. Bản thân nó không ghi xuống phần cứng; nó bật và tắt fand.exe.

Cửa sổ hiện đang bằng tiếng Việt. Bảng dịch các nút và chế độ nằm ở mục "Các từ trong cửa sổ" bên dưới.

![Cửa sổ chính của CPU Fan Control 3D, tab tổng quan](docs/images/main-window.png)

*Ảnh chụp thật của chương trình, lấy từ máy đã thử.*

## CẢNH BÁO

Chương trình này thay đổi tốc độ một quạt bên trong máy tính của bạn. Bạn tự chịu rủi ro khi dùng. Cài đặt quạt sai có thể làm CPU hoặc các bộ phận khác quá nóng; máy có thể chậm, tự tắt hoặc hỏng. Hãy theo dõi nhiệt độ sau khi đổi cài đặt. Phần mềm không có bảo hành (xem LICENSE).

## Chương trình làm gì

- Hiện nhiệt độ CPU, card đồ họa, main và RAM, cùng tốc độ quạt mà các chip báo lên.
- Chỉnh tốc độ quạt CPU theo một trong sáu chế độ: Tự động, Êm, Chuẩn, Mát, Tối đa và Tùy chỉnh.
- Cho bạn tự vẽ đường quạt (tốc độ quạt ứng với từng nhiệt độ) trong cửa sổ.
- Khi dừng chỉnh quạt, quạt được trả về BIOS (phần điều khiển có sẵn trên main).

## Hình 3D thay đổi theo máy tính của bạn

Hình 3D trong cửa sổ được vẽ theo máy tính của bạn:

- **Main đã thử** (MSI MPG B650I EDGE WIFI) có hình riêng của nó, như trong ảnh chụp ở trên.
- **Main desktop khác có tối đa 2 khe RAM, 2 khe M.2 và 1 khe PCIe** hiện cùng hình đó, được ghi là hình minh họa. Đây không phải hình main của bạn.
- **Main desktop có nhiều khe hơn** hiện một main vẽ đơn giản với đúng số khe.
- **Thanh RAM và SSD đang cắm** được hiện trên hình. Nhiệt độ của chúng được hiện ở những chỗ phần cứng báo được.
- **Laptop** hiện một laptop 3D có thể xoay, nắp mở và đóng được. Màn hình của nó hiện nhiệt độ CPU và mức sử dụng CPU. Riêng **MSI Cyborg 14** có hình vẽ theo máy thật: bàn phím, cổng cắm, logo và mặt đáy.

![Hình laptop của CPU Fan Control 3D](docs/images/laptop-view.png)

*Hình xem trước, dùng dữ liệu mẫu. Đây không phải ảnh chụp một laptop đã thử.*

## Yêu cầu

- Windows 10 hoặc Windows 11, 64 bit.
- Driver **PawnIO**. Hãy cài trước từ https://pawnio.eu. Chương trình đọc cảm biến và chỉnh quạt qua driver này. Nếu chưa có, chương trình báo thiếu PawnIO và không bật được chỉnh quạt.
- Quyền quản trị (administrator) khi bật chỉnh quạt. Windows sẽ hỏi xác nhận (User Account Control). Nếu bạn từ chối, quạt vẫn do BIOS điều khiển.

## Cách bắt đầu

1. Cài PawnIO từ https://pawnio.eu trước.
2. Chạy `TemperatureTools-Setup-1.1.1.exe` ở trang Releases (nên dùng từ bản 0.7.0). Với bản zip cũ hơn: giải nén `cpu-fan-control-3d-windows-x64.zip` vào một **thư mục mới, trống**, đừng giải nén thẳng vào Downloads. `fand.exe` chạy bằng quyền quản trị nên không nên có file lạ nằm cạnh nó. Giữ `fand.exe` và `fanui.exe` trong cùng thư mục.
3. Chạy `fanui.exe`. Nếu cửa sổ báo thiếu PawnIO, hãy cài nó rồi chạy lại.
4. Bấm nút bật chỉnh quạt ("Bật chỉnh quạt" trong cửa sổ). Đồng ý khi Windows hỏi quyền quản trị.
5. Trên mọi main trừ main đã thử (MSI MPG B650I EDGE WIFI), chương trình yêu cầu bạn chọn cổng quạt CPU trước. Bấm "Chọn quạt CPU" và làm theo mục "Chọn cổng quạt CPU" bên dưới.

## Bản cài đặt và khởi động cùng Windows

Từ bản 0.7.0 chương trình có thể cài bằng bộ cài đặt (chung với Temperature Widget), vào thư mục Program Files. Tùy chọn khởi động cùng Windows (mặc định bật) làm hai việc:

- `fanui.exe --tray` chạy thành biểu tượng ở khay khi bạn đăng nhập.
- Task "CpuFanControl3D" chạy `fand.exe boot` bằng quyền quản trị. Nó chỉ bật chỉnh quạt **nếu bạn đã bật** trong cửa sổ và sau đó chưa bấm "Dừng chỉnh quạt". Nếu không, nó không làm gì và BIOS vẫn chỉnh quạt.

Nếu fand tự dừng (bị lỗi, hoặc do nâng cấp), menu ở khay và menu trên thanh tiêu đề cửa sổ có mục "Không tự bật chỉnh quạt khi mở máy" để tắt việc tự bật. Nếu `fand.exe` bị tắt ngang, quạt card đồ họa giữ nguyên mức % đặt lần cuối cho tới khi bật lại chỉnh quạt hoặc khởi động lại máy.

`fand stop` tắt chỉnh quạt và quên trạng thái bật. `fand quit` chỉ dừng (quạt về BIOS và driver) nhưng vẫn nhớ; bộ cài đặt dùng lệnh này khi nâng cấp và gỡ cài đặt.

## Chọn cổng quạt CPU

Nút này mở danh sách các cổng quạt mà chương trình chỉnh được, kèm tốc độ từng cổng. Main MSI hiện tên như CPU_FAN, PUMP_FAN và SYS_FAN. Trên đa số main khác, các cổng chỉ có số thứ tự ("Quạt 1", "Quạt 2"...). Khi đó hãy nhận ra quạt CPU qua tốc độ của nó, hoặc xem sách hướng dẫn của main. Nếu không chắc, hãy chọn "Không chỉnh, để BIOS lo".

- **Không chọn cổng bơm.** Bơm của tản nhiệt nước không phải quạt. Chạy nó chậm lại có thể làm mất khả năng làm mát. Chương trình không biết cổng nào đang cắm gì, nên không chặn được nếu bạn chọn nhầm.
- Trước khi dùng cổng bạn chọn, chương trình chạy **thử khoảng 20 giây**. Quạt chạy hết cỡ rồi chậm lại. Nếu cổng có báo tốc độ mà tốc độ không đổi theo lệnh, chương trình trả quạt về BIOS và không dùng cổng đó.
- **Cổng không báo tốc độ thì không kiểm được.** Chương trình vẫn nhận cổng đó và không bao giờ cho chạy dưới 60%. Chỉ chọn khi bạn chắc chắn.
- **Riêng main đã thử,** chương trình dùng ngay cổng CPU_FAN, không hỏi và không chạy thử. Nếu bạn dùng main này mà cắm bơm vào CPU_FAN, hãy bấm "Chọn quạt CPU" rồi chọn "Không chỉnh, để BIOS lo".
- Kết quả thử được lưu cùng các file khác của chương trình (xem "Các file được lưu ở đâu").

## Quạt laptop MSI (thử nghiệm)

**Tình trạng: một chủ máy Cyborg 14 báo là quạt đã làm theo app, nhưng chưa có chi tiết và nhật ký.** Các lần thử khác đều dùng phần cứng giả lập. Có từ bản 0.5.0.

Trên laptop MSI được hỗ trợ, thẻ đầu tiên là "Quạt laptop". Chương trình chỉ đổi giữa các chế độ có sẵn trong máy, không đặt được % và không vẽ được đường quạt.

| Chế độ | Tác dụng |
|---|---|
| Theo máy (mặc định) | Máy tự chỉnh quạt. Chương trình không ghi gì. |
| Êm | Chế độ êm của MSI. Máy có thể ấm hơn và chậm hơn. |
| Tối đa | Cooler Boost: quạt chạy hết cỡ, rất ồn. |

- **Máy nào dùng được:** chỉ laptop MSI có tên firmware bắt đầu bằng `14P1IMS1.1` (Cyborg 14) hoặc `14P1IWS1.1` (Creator M14). Trên laptop khác, chương trình không đổi quạt laptop.
- **Máy phải từng cài MSI Center,** vì chương trình dùng giao diện do MSI Center thêm vào Windows. Hãy đóng MSI Center khi dùng, vì cả hai cùng đổi một cài đặt. Quạt laptop không cần PawnIO.
- **Chương trình hỏi bạn một lần** trước khi đổi lần đầu.
- **Đang êm mà nóng:** CPU từ 90 °C trở lên khoảng 4 giây, hoặc không đọc được nhiệt độ, thì máy về tự động cho tới khi nguội.
- **Trả lại như cũ:** chương trình lưu chế độ ban đầu vào `laptop.txt` trong `C:\Program Files\CPU Fan Control 3D` trước khi đổi. Nó trả lại khi bạn chọn "Theo máy", khi dừng chỉnh quạt, và khi tiến trình con bị lỗi hoặc treo.
- **Máy không làm theo, hoặc phần mềm khác cứ đổi lại:** sau ba lần thử, chương trình thôi và trả lại chế độ ban đầu.
- **Thấy có gì lạ:** bấm "Dừng chỉnh quạt" rồi khởi động lại máy.

Hãy báo kết quả, tốt hay xấu, trong mục Issues, kèm các dòng cuối của `quat.log`.

## Quạt laptop Lenovo IdeaPad Gaming 3 (thử nghiệm)

**Tình trạng: chưa từng chạy trên laptop Lenovo thật, mới thử bằng phần cứng giả lập.** Có từ bản 0.6.0.

Trên IdeaPad Gaming 3, thẻ "Quạt laptop" đổi giữa đúng các chế độ của phím Fn+Q. Không đặt được % và không vẽ được đường quạt.

| Chế độ | Tác dụng |
|---|---|
| Theo máy (mặc định) | Máy tự chỉnh quạt. Chương trình không ghi gì. |
| Êm | Chế độ tiết kiệm của Lenovo: ít ồn hơn, máy chậm hơn. |
| Hiệu năng | Chế độ hiệu năng của Lenovo: quạt và cả bộ xử lý đều chạy mạnh hơn, không phải chỉ riêng quạt. Khi dùng pin, chương trình giữ mức cân bằng. |

- **Máy nào dùng được:** chỉ laptop có tên chứa "IdeaPad Gaming 3" và tự báo là đổi được chế độ. Số của từng chế độ được ghi trong tài liệu cho bản 15ACH6; đời khác có thể khác.
- **Đang chọn chế độ ở đây thì hãy đóng Lenovo Vantage và đừng bấm Fn+Q,** vì chúng cùng đổi một cài đặt. Sau ba lần bị đổi, chương trình thôi và trả lại chế độ ban đầu.
- **Đang êm mà nóng:** CPU từ 90 °C trở lên khoảng 4 giây thì máy về cân bằng cho tới khi nguội. Máy không báo nhiệt độ thì phần này không hoạt động.
- Câu hỏi lần đầu, việc trả lại như cũ và file `laptop.txt` giống như với laptop MSI. Quạt laptop không cần PawnIO.

Hãy báo kết quả, tốt hay xấu, trong mục Issues, kèm các dòng cuối của `quat.log`.

## Quạt laptop Lenovo ThinkPad P1 Gen 2 (thử nghiệm)

**Tình trạng: một chủ máy báo cả hai quạt chạy theo app. Lúc quá nóng, bị lỗi và ngủ rồi thức dậy chưa được thử trên máy thật.** Có từ bản 0.8.0.

Trên ThinkPad P1 Gen 2 (và X1 Extreme Gen 2, cùng dòng BIOS), thẻ "Quạt CPU" và "Quạt VGA" mỗi thẻ có sáu chế độ. Chương trình đặt mức từ 1 đến 7 cho từng quạt. Cả hai quạt đều tính theo thứ nóng hơn trong CPU và VGA, vì chúng làm mát chung.

| Chế độ | Tác dụng |
|---|---|
| Theo máy (quạt CPU, mặc định) | Máy tự chỉnh quạt này. Nếu quạt VGA để "Như CPU" thì chương trình không ghi gì. |
| Như CPU (quạt VGA, mặc định) | Chạy giống quạt CPU. |
| Êm, Chuẩn, Mát | Đường quạt có sẵn, từ ít ồn tới mát hơn. |
| Tối đa | Luôn chạy mức 7. Rất ồn. |
| Tùy chỉnh | Đường quạt bạn tự vẽ. 30% là mức 1, 100% là mức 7. |

- **Máy nào dùng được:** chỉ ThinkPad có phiên bản BIOS bắt đầu bằng `N2O`.
- **Phải cài PawnIO.** Hãy tắt phần mềm quạt khác như TPFanControl trước.
- **Chương trình không bao giờ tắt hẳn quạt** (không dùng mức 0). Muốn quạt được nghỉ khi máy mát thì chọn "Theo máy". Chương trình cũng không dùng chế độ chạy không giới hạn của chip.
- **Khi nóng:** từ 88 °C trở lên trong 3 giây, hoặc không đọc được nhiệt độ CPU, mọi quạt chương trình đang giữ đều chạy mức 7.
- **Trả lại như cũ:** quạt về chế độ tự động của máy khi bạn chọn "Theo máy", khi dừng chỉnh quạt, và khi worker bị lỗi hoặc treo. Nếu cả hai tiến trình bị tắt ngang cùng lúc, quạt giữ mức cuối: hãy bật lại chỉnh quạt hoặc khởi động lại máy.
- **Máy không làm theo** thì sau ba lần chương trình thôi và trả quạt cho máy.
- Windows cũng nói chuyện với chip này cùng lúc và không chờ chương trình. Chương trình đọc lại mọi thứ đã ghi và thử lại khi lỗi, nhưng không loại trừ được hẳn việc đọc hoặc ghi bị chen ngang.

Hãy báo kết quả, tốt hay xấu, trong mục Issues, kèm các dòng cuối của `quat.log`.

## Quy tắc an toàn

Các quy tắc này được viết sẵn trong chương trình. Chúng không thay thế việc bạn tự kiểm tra.

- **CPU từ 88 °C trở lên trong 3 giây: quạt chạy 100%.** Mọi đường quạt cũng lên tới 100% muộn nhất ở 88 °C.
- **Chương trình dừng, bị lỗi hoặc bị treo: quạt được trả về BIOS.** Tiến trình chính canh tiến trình con (worker). Nếu worker chết hoặc không phản hồi, tiến trình chính trả quạt về BIOS. Nếu không trả được, quạt được giữ ở 100%.
- **Cả hai tiến trình bị tắt cùng lúc** (ví dụ trong Task Manager): không còn gì trả quạt về BIOS, quạt giữ nguyên tốc độ cuối. Hãy khởi động lại máy, hoặc bật chỉnh quạt rồi dừng lại.
- **Quạt không có tín hiệu tốc độ (không đọc được vòng/phút): mức thấp nhất là 60%.**
- **Quạt có tín hiệu tốc độ: mức thấp nhất có thể là 30%.** Chương trình chỉ dùng mức này sau khi số đo tốc độ ổn định trong 10 giây.
- **Quạt có tín hiệu tốc độ mà đứng quay 3 giây:** quạt chạy 100% cho tới khi quay lại, và sau đó không xuống dưới 60%.
- **Mất cảm biến nhiệt CPU:** quạt chạy 100% cho an toàn.

## Đã thử trên máy thật

Các dòng được ghi là đã thử được kiểm tra trên máy thật. Các mục còn lại được viết theo tài liệu công khai và **chưa** được thử.

| Mục | Tình trạng |
|---|---|
| Main MSI MPG B650I EDGE WIFI với chip quạt Nuvoton NCT6687D | Đã thử trên máy thật (đọc và chỉnh quạt CPU) |
| Bộ xử lý AMD Ryzen 7 7800X3D | Đã thử trên máy thật |
| Card đồ họa AMD Radeon RX 580 | Đã thử trên máy thật, chỉ đọc (không chỉnh quạt) |
| Windows 11 | Đã thử |
| Chip quạt khác (ITE IT87xx, các chip Nuvoton NCT67xx và NCT668x khác) | Chưa thử |
| Bộ xử lý Intel | Chưa thử |
| Bộ xử lý AMD khác | Chưa thử |
| Card đồ họa NVIDIA và các card khác | Chưa thử |
| Main khác | Chưa thử |
| Nhiệt độ RAM DDR5 | Đã thử (đọc số), trên cùng máy |
| Nhiệt độ RAM DDR4 | Chưa thử |
| Quạt laptop MSI Cyborg 14 và Creator M14 | Thử nghiệm. Một chủ máy Cyborg 14 báo là chạy được, tác giả chưa kiểm tra |
| Quạt laptop Lenovo IdeaPad Gaming 3 | Thử nghiệm. Chưa thử trên laptop thật |
| Quạt laptop Lenovo ThinkPad P1 Gen 2 | Thử nghiệm. Một chủ máy báo cả hai quạt chạy được |
| Laptop khác | Chưa thử. Không chỉnh được quạt |
| Windows 10 | Chưa thử |

Lỗi, treo và dừng: mỗi trường hợp (chương trình bị lỗi, bị treo, hoặc bạn bấm dừng) đã được thử trên máy thật, và lần nào quạt cũng được trả về BIOS. **Chưa thử**: máy ngủ rồi thức dậy, và việc đăng xuất Windows thật.

Nếu máy của bạn nằm trong nhóm "chưa thử", chương trình có thể hiện số sai hoặc không tìm thấy quạt. Hãy so với một chương trình khác trước khi tin các số này.

## Những việc chương trình không làm được

- Quạt card đồ họa (từ bản 0.4.0): mở thẻ "Quạt VGA" để chọn chế độ. Mặc định là "Theo card": driver tự chỉnh, chương trình không đụng vào. Ở chế độ khác, quạt không chạy dưới 40% và chạy 100% khi card từ 85 °C. Card không làm theo thì chương trình trả quạt cho driver. Mới thử thật trên AMD Radeon RX 580. Từ bản 0.7.0 chương trình nạp `atiadlxx.dll` từ thư mục của driver đang chạy (DriverStore), không được mới dùng bản trong System32 (bản này có thể còn sót từ driver khác và không đọc được gì). Card AMD RX 5000 trở lên, NVIDIA và Intel hiện chỉ xem được, chưa chỉnh được.
- Không chỉnh được quạt laptop, trừ các chế độ thử nghiệm cho hai dòng máy MSI, Lenovo IdeaPad Gaming 3 và ThinkPad P1 Gen 2. Xem các mục về quạt laptop ở trên.
- Không báo được cổng USB, vì Windows không cho biết thiết bị USB cắm ở lỗ nào.
- Chương trình chỉ chỉnh một cổng: cổng dùng làm quạt CPU. Các cổng khác chỉ được hiện tốc độ, nếu chip có báo.

## Các từ trong cửa sổ

Cửa sổ hiện bằng tiếng Việt. Các từ chính:

| Trong cửa sổ | Tiếng Anh | Ý nghĩa |
|---|---|---|
| Bật chỉnh quạt | Turn on fan control | Bật fand.exe và chỉnh quạt (hỏi quyền quản trị) |
| Dừng chỉnh quạt | Stop fan control | Dừng chỉnh quạt; quạt trả về BIOS |
| Chọn quạt CPU | Pick CPU fan | Chọn cổng quạt CPU và chạy thử |
| Sửa đường quạt | Edit fan curve | Mở bảng sửa đường quạt tùy chỉnh |
| Xong | Done | Đóng bảng sửa và giữ đường quạt |
| Về mặc định | Reset to default | Đưa đường quạt tùy chỉnh về mặc định |
| Tự động | Automatic | Êm khi máy mát; tự mạnh dần khi CPU hoặc card đồ họa nóng |
| Êm | Quiet | Tốc độ quạt thấp, ít ồn |
| Chuẩn | Standard | Tốc độ quạt vừa phải |
| Mát | Cool | Tốc độ quạt cao hơn để nhiệt độ thấp hơn |
| Tối đa | Maximum | Quạt luôn chạy 100% (có thể rất ồn) |
| Tùy chỉnh | Custom | Dùng đường quạt do bạn đặt |
| Góc nhìn | View angle | Nhìn thẳng, nghiêng, mặt sau và cổng sau của hình main 3D |
| Theo dõi hệ thống | System monitor | Nhiệt độ, xung nhịp, mức sử dụng, quạt và điện áp |

## Các file được lưu ở đâu

- `%LOCALAPPDATA%\CpuFanControl3D`: nhật ký (`quat.log`), cổng quạt đã chọn (`quat.log.fan`), chế độ đã chọn (`quat.log.mode`), kết quả thử cổng (`quat.log.tested`), đường quạt tùy chỉnh (`quat.log.curve`), và nhật ký cũ sau khi bị đổi tên (`quat.log.old`). Bạn có thể xóa các file này. Chương trình sẽ tạo lại khi cần.
- `C:\Program Files\CPU Fan Control 3D`: cài đặt quạt của BIOS được lưu trước khi chương trình đổi lần đầu. Chỉ quản trị viên mới ghi được vào đây. Đừng xóa khi đang dùng chỉnh quạt.

## Tự build từ mã nguồn

Bạn cần bộ công cụ Rust cho Windows (cài bằng rustup). Mã nguồn đã được build và thử với toolchain GNU (`x86_64-pc-windows-gnu`). Từ bản 0.8.0, bản phát hành được build bằng toolchain MSVC (`x86_64-pc-windows-msvc`, thêm `-Ctarget-feature=+crt-static`); bản build này đã qua kiểm thử tự động nhưng chưa chạy thử trên phần cứng thật.

```bat
cd fancore
cargo build --release --bin fand
cd ..\fanui
cargo build --release --bin fanui
```

Chép `fancore\target\release\fand.exe` vào cùng thư mục với `fanui\target\release\fanui.exe`. Chạy kiểm thử đơn vị bằng `cargo test --release --lib` trong mỗi thư mục. Các file PawnIO mà chương trình cần nằm trong `fancore\pawnio`.

Các công cụ nhỏ khác trong `fancore\src\bin` (boardinfo, sensors, ramtemp, gpuinfo và replay) không có trong file zip. Chúng dùng để kiểm tra phần cứng. `boardinfo` được dùng khi báo lỗi (xem bên dưới).

## Cách báo lỗi

Hãy gửi kèm kết quả của `boardinfo`. Build từ mã nguồn như trên, rồi mở PowerShell bằng quyền quản trị trong thư mục `fancore` và chạy:

```bat
cargo run --release --bin boardinfo -- boardinfo.txt
```

Kết quả hiện trên màn hình và được lưu vào `boardinfo.txt`. Trước khi đăng, hãy kiểm tra file. Xóa mọi số serial, địa chỉ MAC hoặc IP, và tên người dùng. Sau đó mở một issue trong dự án này và ghi thêm:

- phiên bản Windows;
- main và bộ xử lý;
- bạn đã làm gì, và bạn mong đợi điều gì;
- vài dòng cuối của `quat.log` (cũng cần kiểm tra thông tin cá nhân).

## Giấy phép và thông báo

- Dự án được cấp phép theo Mozilla Public License 2.0 (MPL-2.0). Toàn văn nằm trong `LICENSE`.
- Các giấy phép khác, và nguồn của các phần lấy từ dự án khác, nằm trong `THIRD-PARTY.md`.
- Dự án này không liên kết với MSI. Ảnh main trong chương trình được làm từ ảnh chụp một sản phẩm của MSI. Tên, logo và ảnh sản phẩm MSI thuộc về MSI. Chúng không nằm trong giấy phép MPL.

## Cảnh báo của Windows về chương trình

Các file exe không có chữ ký số. Windows SmartScreen có thể hiện cảnh báo khi bạn chạy chúng. Chỉ chạy file do chính bạn build, hoặc lấy từ trang phát hành của dự án này.
