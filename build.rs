//! 실행 파일 아이콘을 넣는다. 창·작업 표시줄·트레이가 모두 이 아이콘(자원 번호 1)을 쓴다.

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    embed_resource::compile("assets/app.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("아이콘 자원을 넣지 못했습니다");
}
