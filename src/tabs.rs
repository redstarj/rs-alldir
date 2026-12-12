//! 패널별 탭. 탭은 폴더 위치만 기억하고, 화면에 보이는 목록은 `Panel`이 가진다.
//! `dirs[active]`는 `sync` 때 패널의 현재 폴더를 따라간다.

use std::path::PathBuf;

use crate::panel::{is_my_pc, History, Panel};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tabs {
    pub dirs: Vec<PathBuf>,
    pub active: usize,
    /// `dirs`와 같은 순서의 탭별 이동 기록 (저장하지 않는다).
    hist: Vec<History>,
}

impl Tabs {
    pub fn new(dir: PathBuf) -> Self {
        Self { dirs: vec![dir], active: 0, hist: vec![History::default()] }
    }

    /// 현재 탭의 위치를 패널에 맞춘다.
    pub fn sync(&mut self, panel: &Panel) {
        self.dirs[self.active].clone_from(&panel.current_dir);
        self.hist[self.active].clone_from(&panel.history);
    }

    /// `dir`을 현재 탭 바로 뒤의 새 탭으로 연다.
    pub fn open(&mut self, panel: &mut Panel, dir: PathBuf) {
        self.sync(panel);
        self.active += 1;
        self.dirs.insert(self.active, dir);
        self.hist.insert(self.active, History::default());
        self.show(panel);
    }

    pub fn switch(&mut self, panel: &mut Panel, index: usize) {
        if index == self.active || index >= self.dirs.len() {
            return;
        }
        self.sync(panel);
        self.active = index;
        self.show(panel);
    }

    /// 다음(+1) 또는 이전(-1) 탭으로 돌아가며 옮긴다.
    pub fn cycle(&mut self, panel: &mut Panel, delta: isize) {
        let n = self.dirs.len() as isize;
        if n < 2 {
            return;
        }
        let next = (self.active as isize + delta).rem_euclid(n) as usize;
        self.switch(panel, next);
    }

    /// 탭을 닫는다. 마지막 하나는 닫지 않는다.
    pub fn close(&mut self, panel: &mut Panel, index: usize) {
        if self.dirs.len() < 2 || index >= self.dirs.len() {
            return;
        }
        self.sync(panel);
        let closing_current = index == self.active;
        self.dirs.remove(index);
        self.hist.remove(index);
        if index < self.active || self.active == self.dirs.len() {
            self.active -= 1;
        }
        if closing_current {
            self.show(panel);
        }
    }

    /// 현재 탭의 폴더를 패널에 보여준다. 선택은 비워 안 보이는 파일이 대상이 되지 않게 한다.
    fn show(&self, panel: &mut Panel) {
        panel.clear_selection();
        panel.current_dir.clone_from(&self.dirs[self.active]);
        panel.history.clone_from(&self.hist[self.active]);
        panel.refresh();
    }
}

/// 네 패널의 탭을 저장 형식(`패널\t활성(0/1)\t경로`)으로 바꾼다.
pub fn serialize(tabs: &[Tabs; 4]) -> String {
    let mut out = String::new();
    for (p, t) in tabs.iter().enumerate() {
        for (i, dir) in t.dirs.iter().enumerate() {
            let active = u8::from(i == t.active);
            out.push_str(&format!("{p}\t{active}\t{}\n", dir.to_string_lossy()));
        }
    }
    out
}

/// 저장 형식을 읽는다. 없어진 폴더는 빼고, 남은 탭이 없는 패널은 None.
pub fn parse(text: &str) -> [Option<Tabs>; 4] {
    let mut out: [Option<Tabs>; 4] = [None, None, None, None];
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(p), Some(active), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let dir = PathBuf::from(path);
        let Some(slot) = p.parse::<usize>().ok().and_then(|p| out.get_mut(p)) else {
            continue;
        };
        if !dir.is_dir() && !is_my_pc(&dir) && !crate::archive::exists(&dir) {
            continue;
        }
        match slot {
            Some(t) => {
                t.dirs.push(dir);
                t.hist.push(History::default());
                if active == "1" {
                    t.active = t.dirs.len() - 1;
                }
            }
            None => *slot = Some(Tabs::new(dir)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dirs3(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("qh_tabs_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let out = (base.join("a"), base.join("b"), base.join("c"));
        for d in [&out.0, &out.1, &out.2] {
            fs::create_dir_all(d).unwrap();
        }
        out
    }

    #[test]
    fn each_tab_keeps_its_own_folder() {
        let (a, b, c) = dirs3("keep");
        let mut panel = Panel::new(a.clone());
        let mut tabs = Tabs::new(a.clone());

        tabs.open(&mut panel, b.clone());
        assert_eq!(panel.current_dir, b);
        panel.go_to(&c); // 두 번째 탭에서 이동
        tabs.switch(&mut panel, 0);
        assert_eq!(panel.current_dir, a);
        tabs.switch(&mut panel, 1);
        assert_eq!(panel.current_dir, c);
    }

    #[test]
    fn switching_tabs_clears_the_selection() {
        let (a, b, _) = dirs3("sel");
        fs::write(a.join("f.txt"), "x").unwrap();
        let mut panel = Panel::new(a.clone());
        let mut tabs = Tabs::new(a.clone());
        tabs.open(&mut panel, b);
        tabs.switch(&mut panel, 0);
        panel.select_all();

        tabs.switch(&mut panel, 1);

        assert!(panel.selection.is_empty());
    }

    #[test]
    fn closing_moves_to_a_neighbour_and_keeps_the_last_tab() {
        let (a, b, c) = dirs3("close");
        let mut panel = Panel::new(a.clone());
        let mut tabs = Tabs::new(a.clone());
        tabs.open(&mut panel, b.clone());
        tabs.open(&mut panel, c.clone()); // a b [c]

        tabs.close(&mut panel, 0); // 앞의 탭을 닫아도 보던 탭 유지
        assert_eq!((tabs.dirs.clone(), panel.current_dir.clone()), (vec![b.clone(), c.clone()], c.clone()));
        tabs.close(&mut panel, 1); // 보던 탭을 닫으면 옆 탭
        assert_eq!(panel.current_dir, b);
        tabs.close(&mut panel, 0); // 마지막 하나
        assert_eq!(tabs.dirs, vec![b]);
    }

    #[test]
    fn saved_tabs_come_back_without_missing_folders() {
        let (a, b, c) = dirs3("save");
        let tabs = [
            Tabs { dirs: vec![a.clone(), b.clone(), c.clone()], active: 2, hist: vec![History::default(); 3] },
            Tabs::new(b.clone()),
            Tabs::new(a.join("gone")),
            Tabs::new(c.clone()),
        ];
        let text = serialize(&tabs);
        fs::remove_dir_all(&a).unwrap();

        let back = parse(&text);

        assert_eq!(back[0], Some(Tabs { dirs: vec![b.clone(), c.clone()], active: 1, hist: vec![History::default(); 2] }));
        assert_eq!(back[1], Some(Tabs::new(b)));
        assert_eq!(back[2], None);
        assert_eq!(back[3], Some(Tabs::new(c)));
    }

    #[test]
    fn my_pc_tab_survives_save_and_restore() {
        let (a, _, _) = dirs3("mypc");
        let mut tabs: [Tabs; 4] = std::array::from_fn(|_| Tabs::new(a.clone()));
        tabs[0].dirs.push(crate::panel::my_pc());
        tabs[0].active = 1;
        let back = parse(&serialize(&tabs));
        let t = back[0].clone().unwrap();
        assert_eq!(t.dirs, vec![a, crate::panel::my_pc()]);
        assert_eq!(t.active, 1);
    }

    #[test]
    fn cycling_wraps_around_both_ways() {
        let (a, b, c) = dirs3("cycle");
        let mut panel = Panel::new(a.clone());
        let mut tabs = Tabs::new(a);
        tabs.open(&mut panel, b);
        tabs.open(&mut panel, c.clone());
        assert_eq!(tabs.active, 2);
        tabs.cycle(&mut panel, 1);
        assert_eq!(tabs.active, 0);
        tabs.cycle(&mut panel, -1);
        assert_eq!(tabs.active, 2);
        assert_eq!(panel.current_dir, c);
    }

    #[test]
    fn each_tab_keeps_its_own_history() {
        let root = std::env::temp_dir().join(format!("qh_tab_hist_{}", std::process::id()));
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let mut panel = Panel::new(root.clone());
        let mut tabs = Tabs::new(root.clone());
        panel.go_to(&sub);
        tabs.open(&mut panel, root.clone());
        assert!(!panel.go_back(), "새 탭에는 기록이 없다");
        tabs.switch(&mut panel, 0);
        assert!(panel.go_back());
        assert_eq!(panel.current_dir, root);
    }
}
