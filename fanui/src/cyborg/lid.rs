use super::*;

/// Khiên rồng cùng tông với mặt nắp, sáng hơn chút để thấy trên nền tối.
const SHIELD: u32 = 0x4A4F58;

/// Nắp máy Cyborg 14, vẽ lúc đóng: vỏ nhựa khói, mặt lưng gần đen có khiên rồng,
/// dải khói ở mép bản lề kèm nêm góc phải sau, hai khối bản lề, tab webcam và màn hình.
pub(super) fn draw(m: &mut Model) {
    m.group(Group::Lid);
    let shape = [(X0 + 0.4, HINGE.0), (X1 - 0.4, HINGE.0), (X1 - 0.4, FRONT - 2.5), (X1 - 2.9, FRONT), (X0 + 2.9, FRONT), (X0 + 0.4, FRONT - 2.5)];
    // Viền khói bao quanh, mặt lưng thoai thoải về phía trên.
    m.block(&shape, SCREEN, COVER - 0.7, HAZE, edge(0.5));
    let top = inset(&shape, 0.9);
    m.taper(&shape, &top, COVER - 0.7, COVER, HAZE, fade((X0, HINGE.0), (X1 - 30.0, FRONT), 0x18191C, 0x222428), edge(0.55));
    let z = COVER + 0.01;
    m.closed(&inset(&shape, 5.0), z, ink(0x3A3C41, 1.0, 0.6));
    // Dải khói dọc mép bản lề, chạy hết bề ngang.
    m.face(&rect(X0 + 0.4, HINGE.0, X1 - 0.4, HINGE.0 + 1.5), z, HAZE, 1.0);
    m.line(&[(X0 + 0.4, HINGE.0 + 1.5), (X1 - 0.4, HINGE.0 + 1.5)], z, ink(RIB, 1.0, 0.4));
    // Nêm khói ở góc phải phía sau, hai đèn LED nhỏ.
    let wedge = [(X0 + 157.0, HINGE.0), (X1 - 0.4, HINGE.0), (X1 - 0.4, HINGE.0 + 5.5), (X0 + 157.0, HINGE.0 + 1.5)];
    m.face(&wedge, z + 0.01, HAZE, 1.0);
    m.closed(&wedge, z + 0.02, ink(RIB, 1.0, 0.45));
    for x in [X0 + 160.0, X0 + 165.0] {
        m.face(&ring((x, HINGE.0 + 1.5), 0.6, 10), z + 0.03, 0x9FB2C4, 1.0);
    }
    // Vát nhỏ khói ở góc trước bên trái.
    m.face(&[(X0 + 0.4, FRONT - 2.5), (X0 + 2.9, FRONT), (X0 + 3.9, FRONT - 0.6), (X0 + 1.2, FRONT - 3.3)], z + 0.01, HAZE, 1.0);
    // Khiên MSI và con rồng, đầu hướng lên khi nhìn từ phía sau máy đang mở.
    for p in logo::DRAGON { m.face(p, z, SHIELD, 1.0) }
    // Tab webcam ở mép trước, dốc xuống, dày như khối khói.
    let tab = [(X0 + 47.5, FRONT), (X0 + 122.5, FRONT), (X0 + 120.0, FRONT + 2.6), (X0 + 50.0, FRONT + 2.6)];
    m.block(&tab, SCREEN, COVER - 0.4, HAZE, edge(0.55));
    m.line(&[(X0 + 49.0, FRONT + 1.8), (X0 + 121.0, FRONT + 1.8)], COVER - 0.39, ink(RIB, 1.0, 0.45));
    // Hai khối bản lề. Mép sau dưới được vát vào một chút để khi nắp quay không chạm mặt deck.
    for x in [X0 + 4.0, X0 + 153.0] {
        let base = [(x, 22.6), (x + 13.0, 22.6), (x + 13.0, 29.5), (x, 29.5)];
        let top = [(x, 21.3), (x + 13.0, 21.3), (x + 13.0, 29.5), (x, 29.5)];
        m.taper(&base, &top, 8.65, 11.35, HAZE, HAZE, edge(0.45));
    }
    // Mặt màn hình: viền đen và chữ logo dưới kính.
    let c = MIDDLE.0;
    screen(m);
    m.group(Group::Lid);
    let zs = SCREEN - 0.02;
    let (cy, lens) = (FRONT + 1.2, [(0.95, 0x34363A), (0.55, 0x020203), (0.3, 0x5A1018)]);
    for (r, color) in lens {
        m.decal3(&ring((c, cy), r, 14).iter().map(|q| [q.0, q.1, zs]).collect::<Vec<_>>(), color, 1.0);
    }
    for x in [c - 6.0, c - 4.2] {
        m.face(&ring((x, cy), 0.3, 6), zs - 0.005, 0x1A1B1E, 1.0);
    }
    for i in 0..8 {
        let x = c + 18.0 + i as f32 * 1.6;
        m.line3(&[[x, FRONT + 0.5, zs - 0.005], [x, FRONT + 2.1, zs - 0.005]], ink(HOLE, 1.2, 0.9));
    }
    for p in logo::MSI { m.decal3(&p.iter().map(|q| [q.0, q.1, zs - 0.005]).collect::<Vec<_>>(), 0xB4B8BF, 1.0) }
    // Mặt khối bản lề nhô ra trước viền màn hình.
    for x in [X0 + 4.0, X0 + 153.0] {
        let q = rect(x, HINGE.0, x + 13.0, 29.5).map(|p| [p.0, p.1, 8.63]);
        m.decal3(&q, HAZE, 1.0);
        m.line3(&[q[0], q[1], q[2], q[3], q[0]], edge(0.45));
    }
}
