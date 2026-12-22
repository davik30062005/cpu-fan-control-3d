//! In số đo của card đồ họa từ mọi nguồn, hai lần cách nhau một giây. Không cần quyền admin.
use fancore::gpu;

fn main() {
    print!("{}", gpu::report());
    std::thread::sleep(std::time::Duration::from_secs(1));
    print!("--- sau 1 giây ---\n{}", gpu::report());
}
