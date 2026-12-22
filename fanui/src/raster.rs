//! Bộ vẽ bằng CPU: mảng màu và đường mịn cạnh, ảnh dán, che khuất theo chiều sâu.
//! Tọa độ là điểm ảnh thật trong cửa sổ, màu 0xRRGGBB, độ đậm 0..1.

pub type P = (f32, f32);
/// Điểm 3D đã chiếu: x, y trên màn hình và độ gần (lớn hơn là gần người xem hơn).
pub type V = (f32, f32, f32);

/// Trộn `a` sang `b` theo phần `k` (0..=256).
#[inline(always)]
fn lerp(a: u32, b: u32, k: u32) -> u32 {
    let j = 256 - k;
    ((a & 0xFF00FF) * j + (b & 0xFF00FF) * k) >> 8 & 0xFF00FF | ((a & 0xFF00) * j + (b & 0xFF00) * k) >> 8 & 0xFF00
}
#[inline(always)]
fn level(a: f32) -> u32 { (a * 256.0 + 0.5).clamp(0.0, 256.0) as u32 }

/// Trộn hai màu, `k` từ 0 (màu a) đến 1 (màu b).
pub fn mix(a: u32, b: u32, k: f32) -> u32 { lerp(a & 0xFFFFFF, b & 0xFFFFFF, level(k)) }
/// Nhân hai màu: trắng giữ nguyên màu kia, đen cho ra đen.
pub fn multiply(a: u32, b: u32) -> u32 {
    [16, 8, 0].iter().fold(0, |c, s| c | ((a >> s & 255) * (b >> s & 255) / 255) << s)
}

/// Một vùng điểm ảnh của cửa sổ. `x0, y0` là vị trí góc trái trên của vùng trong cửa sổ.
pub struct Frame<'a> {
    px: &'a mut [u32],
    acc: Vec<f32>,
    pub x0: i32,
    pub y0: i32,
    pub w: i32,
    pub h: i32,
    clip: [i32; 4],
}

impl<'a> Frame<'a> {
    pub fn new(px: &'a mut [u32], x0: i32, y0: i32, w: i32, h: i32) -> Self {
        assert_eq!(px.len(), w as usize * h as usize);
        Self { px, acc: vec![], x0, y0, w, h, clip: [0, 0, w, h] }
    }
    /// Chỉ vẽ trong khung này cho đến khi gọi `unclip`.
    pub fn clip(&mut self, l: f32, t: f32, r: f32, b: f32) {
        let (x, y) = (self.x0 as f32, self.y0 as f32);
        self.clip = [((l - x).round() as i32).clamp(0, self.w), ((t - y).round() as i32).clamp(0, self.h),
            ((r - x).round() as i32).clamp(0, self.w), ((b - y).round() as i32).clamp(0, self.h)];
    }
    pub fn unclip(&mut self) { self.clip = [0, 0, self.w, self.h] }
    /// Khung này có chạm vùng đang vẽ không.
    pub fn sees(&self, l: f32, t: f32, r: f32, b: f32) -> bool {
        r > self.x0 as f32 && b > self.y0 as f32 && l < (self.x0 + self.w) as f32 && t < (self.y0 + self.h) as f32
    }
    /// Đặt màu cho mọi điểm ảnh theo vị trí trong cửa sổ, dùng cho nền.
    pub fn each(&mut self, f: impl Fn(i32, i32) -> u32) {
        for (y, row) in self.px.chunks_exact_mut(self.w as usize).enumerate() {
            for (x, p) in row.iter_mut().enumerate() { *p = f(self.x0 + x as i32, self.y0 + y as i32) }
        }
    }

    /// Tô đa giác.
    pub fn poly(&mut self, pts: &[P], color: u32, alpha: f32) { self.poly_with(pts, |_, _| color, alpha) }
    /// Tô đa giác, màu lấy theo vị trí.
    pub fn poly_with(&mut self, pts: &[P], color: impl Fn(f32, f32) -> u32, alpha: f32) {
        let e: Vec<_> = (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).collect();
        self.cover(&e, color, alpha);
    }
    /// Đường gấp khúc.
    pub fn line(&mut self, pts: &[P], width: f32, color: u32, alpha: f32) {
        let mut e = Vec::with_capacity(pts.len() * 4);
        for i in 1..pts.len() {
            let ((x0, y0), (x1, y1)) = (pts[i - 1], pts[i]);
            let n = (x1 - x0).hypot(y1 - y0);
            if !(n > 1e-4) { continue }
            let (ux, uy) = ((x1 - x0) / n * width / 2.0, (y1 - y0) / n * width / 2.0);
            // Kéo dài nửa bề rộng ở chỗ gấp khúc để hai đoạn liền nhau.
            let (s, t) = ((i > 1) as i32 as f32, (i + 1 < pts.len()) as i32 as f32);
            let (a, b) = ((x0 - ux * s, y0 - uy * s), (x1 + ux * t, y1 + uy * t));
            let q = [(a.0 - uy, a.1 + ux), (b.0 - uy, b.1 + ux), (b.0 + uy, b.1 - ux), (a.0 + uy, a.1 - ux)];
            for j in 0..4 { e.push((q[j], q[(j + 1) % 4])) }
        }
        self.cover(&e, |_, _| color, alpha);
    }
    /// Đường khép kín.
    pub fn outline(&mut self, pts: &[P], width: f32, color: u32, alpha: f32) {
        let v: Vec<P> = pts.iter().chain(pts.iter().take(2)).copied().collect();
        self.line(&v[..pts.len() + 1], width, color, alpha);
    }

    /// Tính phần diện tích bị phủ của từng điểm ảnh rồi tô. Các đa giác chồng nhau được gộp lại.
    fn cover(&mut self, edges: &[(P, P)], color: impl Fn(f32, f32) -> u32, alpha: f32) {
        let (ox, oy) = (self.x0 as f32, self.y0 as f32);
        let b = edges.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, (p, _)| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
        let [cl, ct, cr, cb] = self.clip;
        let (l, t) = (((b[0] - ox).floor() as i32).max(cl), ((b[1] - oy).floor() as i32).max(ct));
        let (r, d) = (((b[2] - ox).ceil() as i32).min(cr), ((b[3] - oy).ceil() as i32).min(cb));
        if l >= r || t >= d || edges.iter().any(|(p, _)| !(p.0 + p.1).is_finite()) { return }
        let (w, h) = ((r - l) as usize, (d - t) as usize);
        self.acc.clear();
        self.acc.resize((w + 2) * h, 0.0);
        let shift = |p: P| (p.0 - ox - l as f32, p.1 - oy - t as f32);
        for &(p, q) in edges {
            // Cắt cạnh ở hai mép vùng vẽ, để phần nhìn thấy không phụ thuộc vào vùng đang vẽ lại.
            let (p, q) = (shift(p), shift(q));
            let at = |x: f32| ((x - p.0) / (q.0 - p.0)).clamp(0.0, 1.0);
            let (mut a, mut b) = if p.0 == q.0 { (0.0, 1.0) } else { (at(0.0), at(w as f32)) };
            if a > b { std::mem::swap(&mut a, &mut b) }
            let mid = |t: f32| if t <= 0.0 { p } else if t >= 1.0 { q } else { (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t) };
            let v = [p, mid(a), mid(b), q];
            for i in 0..3 { accumulate(&mut self.acc, w, h, v[i], v[i + 1]) }
        }
        for y in 0..h {
            let mut sum = 0.0;
            let start = (t as usize + y) * self.w as usize + l as usize;
            let wy = oy + (t as usize + y) as f32 + 0.5;
            for (x, (p, a)) in self.px[start..start + w].iter_mut().zip(&self.acc[y * (w + 2)..]).enumerate() {
                sum += a;
                let k = level(sum.abs().min(1.0) * alpha);
                if k > 0 { *p = lerp(*p, color(ox + (l as usize + x) as f32 + 0.5, wy), k) }
            }
        }
    }
}

/// Cộng phần diện tích bên phải cạnh p-q vào bảng `acc` (mỗi hàng w + 2 ô).
fn accumulate(acc: &mut [f32], w: usize, h: usize, p: P, q: P) {
    if p.1 == q.1 { return }
    let (dir, p, q) = if p.1 < q.1 { (1.0, p, q) } else { (-1.0, q, p) };
    let slope = (q.0 - p.0) / (q.1 - p.1);
    for y in (p.1.max(0.0) as usize)..h.min(q.1.max(0.0).ceil() as usize) {
        let (ya, yb) = ((y as f32).max(p.1), ((y + 1) as f32).min(q.1));
        let d = (yb - ya) * dir;
        let edge = |y: f32| (p.0 + (y - p.1) * slope).clamp(0.0, w as f32);
        let (xa, xb) = (edge(ya), edge(yb));
        let (x0, x1) = if xa < xb { (xa, xb) } else { (xb, xa) };
        let row = &mut acc[y * (w + 2)..][..w + 2];
        let i = x0 as usize;
        let last = x1.ceil() as usize;
        if last <= i + 1 {
            let m = 0.5 * (x0 + x1) - i as f32;
            row[i] += d * (1.0 - m);
            row[i + 1] += d * m;
            continue;
        }
        // Cạnh thoải đi qua nhiều điểm ảnh: chia diện tích theo từng ô.
        let s = 1.0 / (x1 - x0);
        let area = |x: f32| { let t = (x - x0).max(0.0); if x >= x1 { x - 0.5 * (x0 + x1) } else { 0.5 * s * t * t } };
        let mut before = 0.0;
        let mut done = 0.0;
        for (c, cell) in row[i..=last].iter_mut().enumerate() {
            let now = area((i + c + 1) as f32);
            let covered = now - before;
            *cell += d * (covered - done);
            done = covered;
            before = now;
        }
    }
}

/// Ảnh để dán, kèm bản thu nhỏ một nửa cho lúc main hiện nhỏ. Byte cao nhất là độ đục.
pub struct Texture { px: std::borrow::Cow<'static, [u8]>, w: usize, h: usize, half: Vec<u32> }
impl Texture {
    pub fn new(px: &'static [u8], w: usize) -> Self {
        let mut t = Self { px: px.into(), w, h: px.len() / 4 / w, half: vec![] };
        for y in 0..t.h / 2 {
            for x in 0..w / 2 {
                let q = [t.get(2 * x, 2 * y), t.get(2 * x + 1, 2 * y), t.get(2 * x, 2 * y + 1), t.get(2 * x + 1, 2 * y + 1)];
                t.half.push([0, 8, 16].iter().fold(q[0] & 0xFF000000, |c, s| c | (q.iter().map(|p| p >> s & 255).sum::<u32>() / 4) << s));
            }
        }
        t
    }
    #[inline(always)]
    fn get(&self, x: usize, y: usize) -> u32 { let i = (y * self.w + x) * 4; u32::from_le_bytes(self.px[i..i + 4].try_into().unwrap_or_default()) }
    /// Màu tại một điểm, trộn bốn điểm ảnh lân cận.
    #[inline(always)]
    pub fn at(&self, u: f32, v: f32, small: bool) -> u32 {
        let (k, w, h) = if small { (0.5, self.w / 2, self.h / 2) } else { (1.0, self.w, self.h) };
        let (u, v) = ((u * k - 0.5).clamp(0.0, w as f32 - 1.01), (v * k - 0.5).clamp(0.0, h as f32 - 1.01));
        let (x, y) = (u as usize, v as usize);
        let (a, b) = (((u - x as f32) * 256.0) as u32, ((v - y as f32) * 256.0) as u32);
        let get = |x, y| if small { self.half[y * w + x] } else { self.get(x, y) };
        let c = get(x, y);
        lerp(lerp(c, get(x + 1, y), a), lerp(get(x, y + 1), get(x + 1, y + 1), a), b) | c & 0xFF000000
    }
}

/// Vệt mờ của `Space::skin_blur`: tâm và bán kính của hình tròn trong ảnh, góc quét (radian) và số mẫu tối đa.
pub struct Blur { pub centre: P, pub radius: f32, pub turn: f32, pub copies: usize }

/// Vùng vẽ 3D: vật gần che vật xa ở mọi góc xoay.
pub struct Space<'f, 'a> {
    f: &'f mut Frame<'a>,
    depth: Vec<f32>,
    l: i32,
    t: i32,
    w: i32,
    h: i32,
}

impl<'f, 'a> Space<'f, 'a> {
    /// Mở vùng 3D trong khung cho trước; None nếu khung nằm ngoài phần đang vẽ.
    pub fn new(f: &'f mut Frame<'a>, l: f32, t: f32, r: f32, b: f32) -> Option<Self> {
        f.clip(l, t, r, b);
        let [l, t, r, b] = f.clip;
        f.unclip();
        let (w, h) = (r - l, b - t);
        (w > 0 && h > 0).then(|| Self { f, depth: vec![0.0; w as usize * h as usize], l, t, w, h })
    }
    fn origin(&self) -> P { ((self.f.x0 + self.l) as f32, (self.f.y0 + self.t) as f32) }

    /// Mặt phẳng. `t` là vị trí của từng đỉnh trên dải màu `c[0]`..`c[1]`.
    /// `lift` > 1 đưa mặt lại gần người xem một chút; `solid` thì che các vật phía sau.
    pub fn face(&mut self, pts: &[V], t: &[f32], c: [u32; 2], alpha: f32, lift: f32, solid: bool) {
        let (ox, oy) = self.origin();
        let n = pts.len();
        let (top, bottom) = pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        let (y0, y1) = (((top - oy - 0.5).ceil() as i32).max(0), ((bottom - oy - 0.5).ceil() as i32).min(self.h));
        if n < 3 || y0 >= y1 { return }
        // Ba đỉnh xa nhau nhất quyết định mặt phẳng.
        let cross = |i: usize| (pts[i].0 - pts[0].0) * (pts[i + 1].1 - pts[0].1) - (pts[i + 1].0 - pts[0].0) * (pts[i].1 - pts[0].1);
        let i = (1..n - 1).max_by(|a, b| cross(*a).abs().total_cmp(&cross(*b).abs())).unwrap_or(1);
        let area = cross(i);
        if area.abs() < 0.02 { return }
        let (a, b, o) = (pts[i], pts[i + 1], pts[0]);
        let plane = |v0: f32, va: f32, vb: f32| {
            let (da, db) = (va - v0, vb - v0);
            ((da * (b.1 - o.1) - db * (a.1 - o.1)) / area, (db * (a.0 - o.0) - da * (b.0 - o.0)) / area)
        };
        let (zx, zy) = plane(o.2, a.2, b.2);
        let flat = c[0] == c[1];
        let (tx, ty) = if flat { (0.0, 0.0) } else { plane(t[0], t[i], t[i + 1]) };
        let k = level(alpha);
        let mut cuts: Vec<f32> = Vec::with_capacity(8);
        for y in y0..y1 {
            let yc = y as f32 + 0.5 + oy;
            cuts.clear();
            for i in 0..n {
                let (p, q) = (pts[i], pts[(i + 1) % n]);
                if (p.1 <= yc) != (q.1 <= yc) { cuts.push(p.0 + (yc - p.1) * (q.0 - p.0) / (q.1 - p.1)) }
            }
            cuts.sort_by(f32::total_cmp);
            for s in cuts.chunks_exact(2) {
                let (xa, xb) = (((s[0] - ox - 0.5).ceil() as i32).max(0), ((s[1] - ox - 0.5).ceil() as i32).min(self.w));
                if xa >= xb { continue }
                let (dx, dy) = (xa as f32 + 0.5 + ox - o.0, yc - o.1);
                let mut z = (o.2 + zx * dx + zy * dy) * lift;
                let mut u = if flat { 0.0 } else { t[0] + tx * dx + ty * dy };
                let at = |x: i32| (y as usize * self.w as usize + x as usize, ((self.t + y) as usize * self.f.w as usize) + (self.l + x) as usize);
                let (d, p) = (at(xa), (xb - xa) as usize);
                let depth = &mut self.depth[d.0..d.0 + p];
                for (q, px) in depth.iter_mut().zip(&mut self.f.px[d.1..d.1 + p]) {
                    if z >= *q {
                        let color = if flat { c[0] } else { lerp(c[0], c[1], level(u)) };
                        *px = if k >= 256 { color } else { lerp(*px, color, k) };
                        if solid { *q = z }
                    }
                    z += zx * lift;
                    u += tx;
                }
            }
        }
    }

    /// Mặt phẳng dán ảnh, che các vật phía sau. Điểm ảnh có độ đục 0 trong ảnh là lỗ thủng.
    pub fn skin(&mut self, pts: &[V], uv: &[P], tex: &Texture, alpha: f32) {
        let k = level(alpha);
        self.scan_skin(pts, uv, |q, px, zz, u, v, small| {
            let c = tex.at(u, v, small);
            if c >> 24 == 0 { return }
            *px = if k >= 256 { c & 0xFFFFFF } else { lerp(*px & 0xFFFFFF, c & 0xFFFFFF, k) };
            *q = zz;
        });
    }

    /// Như `skin` nhưng ảnh còn được lấy mẫu ở các góc quay phụ quanh tâm `blur.centre` trong ảnh,
    /// từ 0 đến `blur.turn` radian, rồi lấy trung bình (vệt mờ chuyển động).
    /// Điểm càng gần tâm càng ít mẫu; chỗ chỉ một phần số mẫu không phải lỗ thủng thì nhạt đi tương ứng.
    pub fn skin_blur(&mut self, pts: &[V], uv: &[P], tex: &Texture, alpha: f32, blur: &Blur) {
        // Bước quay giữa hai mẫu liền nhau khi có `n` mẫu.
        let step: Vec<(f32, f32)> = (0..=blur.copies).map(|n| (blur.turn / n.max(2).saturating_sub(1) as f32).sin_cos()).collect();
        self.scan_skin(pts, uv, |q, px, zz, u, v, small| {
            let (mut x, mut y) = (u - blur.centre.0, v - blur.centre.1);
            let n = 1 + ((x.hypot(y) / blur.radius).min(1.0) * (blur.copies - 1) as f32).ceil() as usize;
            let (sn, cs) = step[n];
            let (mut sum, mut seen) = ([0u32; 3], 0u32);
            for _ in 0..n {
                let m = tex.at(blur.centre.0 + x, blur.centre.1 + y, small);
                if m >> 24 != 0 {
                    for (t, sh) in sum.iter_mut().zip([16, 8, 0]) { *t += m >> sh & 255 }
                    seen += 1;
                }
                (x, y) = (x * cs - y * sn, x * sn + y * cs);
            }
            if seen == 0 { return }
            let c = sum.iter().zip([16, 8, 0]).fold(0, |c, (t, sh)| c | (t / seen) << sh);
            *px = lerp(*px & 0xFFFFFF, c, level(alpha * seen as f32 / n as f32));
            *q = zz;
        });
    }

    /// Duyệt các điểm ảnh của mặt dán ảnh đang nằm trước vật khác,
    /// gọi `put(độ sâu, màu điểm ảnh, độ sâu của điểm, u, v trong ảnh, có nên dùng ảnh thu nhỏ không)`.
    #[inline(always)]
    fn scan_skin(&mut self, pts: &[V], uv: &[P], mut put: impl FnMut(&mut f32, &mut u32, f32, f32, f32, bool)) {
        let (ox, oy) = self.origin();
        let n = pts.len();
        let (top, bottom) = pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        let (y0, y1) = (((top - oy - 0.5).ceil() as i32).max(0), ((bottom - oy - 0.5).ceil() as i32).min(self.h));
        if n < 3 || y0 >= y1 { return }
        let twice = |p: &dyn Fn(usize) -> P| (0..n).map(|i| { let (a, b) = (p(i), p((i + 1) % n)); a.0 * b.1 - b.0 * a.1 }).sum::<f32>();
        let (screen, image) = (twice(&|i| (pts[i].0, pts[i].1)).abs(), twice(&|i| uv[i]).abs());
        if screen < 0.5 { return }
        let small = image > 2.4 * screen;
        let cross = |i: usize| (pts[i].0 - pts[0].0) * (pts[i + 1].1 - pts[0].1) - (pts[i + 1].0 - pts[0].0) * (pts[i].1 - pts[0].1);
        let i = (1..n - 1).max_by(|a, b| cross(*a).abs().total_cmp(&cross(*b).abs())).unwrap_or(1);
        let area = cross(i);
        if area.abs() < 0.02 { return }
        let (o, a, b) = (pts[0], pts[i], pts[i + 1]);
        // Giá trị tại đỉnh đầu, độ dốc theo x và y. Vị trí trong ảnh nhân độ gần thì thay đổi đều trên màn hình.
        let plane = |f: &dyn Fn(usize) -> f32| {
            let (v0, da, db) = (f(0), f(i) - f(0), f(i + 1) - f(0));
            (v0, (da * (b.1 - o.1) - db * (a.1 - o.1)) / area, (db * (a.0 - o.0) - da * (b.0 - o.0)) / area)
        };
        let (z, u, v) = (plane(&|i| pts[i].2), plane(&|i| uv[i].0 * pts[i].2), plane(&|i| uv[i].1 * pts[i].2));
        let mut cuts: Vec<f32> = Vec::with_capacity(8);
        for y in y0..y1 {
            let yc = y as f32 + 0.5 + oy;
            cuts.clear();
            for i in 0..n {
                let (p, q) = (pts[i], pts[(i + 1) % n]);
                if (p.1 <= yc) != (q.1 <= yc) { cuts.push(p.0 + (yc - p.1) * (q.0 - p.0) / (q.1 - p.1)) }
            }
            cuts.sort_by(f32::total_cmp);
            for s in cuts.chunks_exact(2) {
                let (xa, xb) = (((s[0] - ox - 0.5).ceil() as i32).max(0), ((s[1] - ox - 0.5).ceil() as i32).min(self.w));
                if xa >= xb { continue }
                let (dx, dy) = (xa as f32 + 0.5 + ox - o.0, yc - o.1);
                let at = |p: (f32, f32, f32)| p.0 + p.1 * dx + p.2 * dy;
                let (mut zz, mut uu, mut vv) = (at(z), at(u), at(v));
                let d = (y * self.w + xa) as usize;
                let f = ((self.t + y) * self.f.w + self.l + xa) as usize;
                let len = (xb - xa) as usize;
                for (q, px) in self.depth[d..d + len].iter_mut().zip(&mut self.f.px[f..f + len]) {
                    if zz >= *q { put(q, px, zz, uu / zz, vv / zz, small) }
                    zz += z.1;
                    uu += u.1;
                    vv += v.1;
                }
            }
        }
    }

    /// Đoạn thẳng mịn cạnh, bị che bởi các mặt ở gần hơn.
    pub fn edge(&mut self, a: V, b: V, c: [u32; 2], width: f32, alpha: f32, lift: f32) {
        let (ox, oy) = self.origin();
        let steep = (b.1 - a.1).abs() > (b.0 - a.0).abs();
        // u chạy theo chiều dài hơn, v là chiều còn lại.
        let turn = |p: V| if steep { (p.1 - oy, p.0 - ox, p.2) } else { (p.0 - ox, p.1 - oy, p.2) };
        let (mut a, mut b, mut c) = (turn(a), turn(b), c);
        if a.0 > b.0 { std::mem::swap(&mut a, &mut b); c.swap(0, 1) }
        let (nu, nv) = if steep { (self.h, self.w) } else { (self.w, self.h) };
        let length = (b.0 - a.0).max(1e-3);
        let slope = (b.1 - a.1) / length;
        let half = 0.5 * width * (1.0 + slope * slope).sqrt();
        for u in (a.0.floor() as i32).max(0)..(b.0.ceil() as i32).min(nu) {
            let along = ((u + 1) as f32).min(b.0) - (u as f32).max(a.0);
            let k = ((u as f32 + 0.5 - a.0) / length).clamp(0.0, 1.0);
            let v = a.1 + slope * length * k;
            let z = (a.2 + (b.2 - a.2) * k) * lift;
            let color = if c[0] == c[1] { c[0] } else { lerp(c[0], c[1], level(k)) };
            let (lo, hi) = (v - half, v + half);
            for j in (lo.floor() as i32).max(0)..(hi.ceil() as i32).min(nv) {
                let (x, y) = if steep { (j, u) } else { (u, j) };
                if z >= self.depth[y as usize * self.w as usize + x as usize] {
                    let cover = ((j + 1) as f32).min(hi) - (j as f32).max(lo);
                    let p = &mut self.f.px[(self.t + y) as usize * self.f.w as usize + (self.l + x) as usize];
                    *p = lerp(*p, color, level(cover * along * alpha));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn total(px: &[u32]) -> f32 { px.iter().map(|p| (p & 255) as f32 / 255.0).sum() }

    #[test]
    fn polygon_area_is_exact() {
        let mut px = vec![0; 40 * 40];
        // Tam giác 20 x 30, đặt lệch giữa các điểm ảnh.
        Frame::new(&mut px, 0, 0, 40, 40).poly(&[(5.3, 4.7), (25.3, 4.7), (5.3, 34.7)], 0xFF, 1.0);
        assert!((total(&px) - 300.0).abs() < 3.0, "{}", total(&px));
    }
    #[test]
    fn line_area_matches_length_times_width() {
        for end in [(30.0, 12.0), (12.0, 33.0), (33.0, 33.0)] {
            let mut px = vec![0; 40 * 40];
            Frame::new(&mut px, 0, 0, 40, 40).line(&[(5.0, 5.0), end], 2.0, 0xFF, 1.0);
            let want = 2.0 * (end.0 - 5.0f32).hypot(end.1 - 5.0);
            assert!((total(&px) - want).abs() < 2.0, "{end:?}: {} thay vì {want}", total(&px));
        }
    }
    #[test]
    fn parts_outside_are_cut_not_crashed() {
        let mut px = vec![0; 16 * 16];
        let mut f = Frame::new(&mut px, 100, 100, 16, 16);
        f.poly(&[(-1e4, -1e4), (1e4, -1e4), (1e4, 1e4), (-1e4, 1e4)], 0xFF, 1.0);
        f.line(&[(90.0, 108.0), (130.0, 109.0)], 3.0, 0xFF00, 1.0);
        f.line(&[(f32::NAN, 0.0), (5.0, 5.0)], 3.0, 0xFF0000, 1.0);
        let mut s = Space::new(&mut f, 0.0, 0.0, 500.0, 500.0).unwrap();
        s.edge((-50.0, 104.0, 1.0), (900.0, 130.0, 1.0), [0xFFFFFF; 2], 2.0, 1.0, 1.0);
        s.face(&[(-9e3, -9e3, 1.0), (9e3, 0.0, 1.0), (0.0, 9e3, 1.0)], &[0.0; 3], [0xFF; 2], 1.0, 1.0, true);
        assert!(px.iter().all(|p| p & 0xFF == 0xFF));
    }
    #[test]
    fn near_face_hides_far_line() {
        let mut px = vec![0; 20 * 20];
        let mut f = Frame::new(&mut px, 0, 0, 20, 20);
        let mut s = Space::new(&mut f, 0.0, 0.0, 20.0, 20.0).unwrap();
        s.face(&[(0.0, 0.0, 1.1), (20.0, 0.0, 1.1), (20.0, 20.0, 1.1), (0.0, 20.0, 1.1)], &[0.0; 4], [0x10; 2], 1.0, 1.0, true);
        s.edge((0.0, 10.0, 1.0), (20.0, 10.0, 1.0), [0xFFFFFF; 2], 3.0, 1.0, 1.0);
        assert!(px.iter().all(|p| *p == 0x10));
    }
    #[test]
    fn picture_keeps_its_place_and_holes() {
        // Ảnh 8 x 8: màu là số thứ tự cột, hàng; cột 0 là lỗ thủng.
        let img: &'static [u8] = Vec::leak((0..64u8).flat_map(|i| [i % 8 * 10, i / 8 * 10, 0, if i % 8 == 0 { 0 } else { 255 }]).collect());
        let tex = Texture::new(img, 8);
        let mut px = vec![0xABCDEF; 16 * 16];
        let mut f = Frame::new(&mut px, 0, 0, 16, 16);
        let mut s = Space::new(&mut f, 0.0, 0.0, 16.0, 16.0).unwrap();
        s.skin(&[(4.0, 4.0, 1.0), (12.0, 4.0, 1.0), (12.0, 12.0, 1.0), (4.0, 12.0, 1.0)], &[(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)], &tex, 1.0);
        assert_eq!((px[8 * 16 + 4], px[3 * 16 + 8], px[8 * 16 + 12]), (0xABCDEF, 0xABCDEF, 0xABCDEF));
        for (x, y) in [(5, 4), (8, 8), (10, 11)] {
            let c = px[y * 16 + x];
            assert!((c & 255).abs_diff((x as u32 - 4) * 10) <= 1 && (c >> 8 & 255).abs_diff((y as u32 - 4) * 10) <= 1, "{x},{y}: {c:06X}");
        }
    }
    #[test]
    fn partial_repaint_matches_full() {
        let draw = |f: &mut Frame| {
            f.each(|x, y| ((x ^ y) & 15) as u32);
            f.poly(&[(20.0, 20.0), (180.0, 60.0), (90.0, 170.0)], 0x00F0FF, 0.7);
            f.line(&[(10.0, 190.0), (190.0, 30.0)], 2.5, 0xFF9900, 1.0);
        };
        let mut full = vec![0; 200 * 200];
        draw(&mut Frame::new(&mut full, 0, 0, 200, 200));
        let mut part = vec![0; 120 * 120];
        draw(&mut Frame::new(&mut part, 40, 40, 120, 120));
        for y in 0..120 { for x in 0..120 {
            let (a, b) = (full[(y + 40) * 200 + x + 40], part[y * 120 + x]);
            for s in [0, 8, 16] { assert!((a >> s & 255).abs_diff(b >> s & 255) <= 1, "{x},{y}: {a:06X} {b:06X}") }
        } }
    }
}
