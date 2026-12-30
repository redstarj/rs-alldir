//! 문서 미리보기를 따로 그리는 화면.
//! 큰 표 문서는 요소가 수천 개라, 앱 화면에 그대로 넣으면 비밀번호를 한 글자 칠 때마다
//! 문서 전체를 다시 만들어 입력이 끊긴다. 내용이 같으면 지난 그림을 그대로 쓴다.

use std::sync::Arc;

use gpui::*;

use crate::{docview, lang, theme::Theme};

pub(crate) struct DocPane {
    blocks: Arc<Vec<docview::Block>>,
    theme: Theme,
    lang: lang::Lang,
    id: &'static str,
}

impl DocPane {
    /// 지금 화면이 이 내용·색·언어 그대로인가. 아니면 새로 만든다.
    fn shows(&self, blocks: &Arc<Vec<docview::Block>>, theme: &Theme, lang: lang::Lang) -> bool {
        Arc::ptr_eq(&self.blocks, blocks) && self.theme == *theme && self.lang == lang
    }
}

impl Render for DocPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::doc_element(&self.blocks, &self.theme, self.id)
    }
}

/// `slot`에 담아 둔 문서 화면을 돌려준다. 내용이 바뀌면 새로 만들어 낡은 그림이 남지 않는다.
pub(crate) fn cached_doc<V: 'static>(
    slot: &mut Option<Entity<DocPane>>,
    blocks: &Arc<Vec<docview::Block>>,
    theme: &Theme,
    id: &'static str,
    cx: &mut Context<V>,
) -> AnyElement {
    let lang = lang::current();
    let pane = match slot {
        Some(pane) if pane.read(cx).shows(blocks, theme, lang) => pane.clone(),
        _ => {
            let pane = cx.new(|_| DocPane { blocks: blocks.clone(), theme: theme.clone(), lang, id });
            *slot = Some(pane.clone());
            pane
        }
    };
    AnyView::from(pane).cached(StyleRefinement::default().size_full()).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::DocPane;
    use crate::{docview, lang, theme::Theme};
    use std::sync::Arc;

    #[test]
    fn a_document_is_redrawn_only_when_what_it_shows_changes() {
        let blocks = Arc::new(vec![docview::Block::Para("가".into())]);
        let theme = Theme::dark();
        let pane = DocPane { blocks: blocks.clone(), theme: theme.clone(), lang: lang::Lang::Ko, id: "d" };
        assert!(pane.shows(&blocks, &theme, lang::Lang::Ko));
        // 같은 글이라도 새로 읽은 문서면 다시 그린다.
        assert!(!pane.shows(&Arc::new(vec![docview::Block::Para("가".into())]), &theme, lang::Lang::Ko));
        assert!(!pane.shows(&blocks, &Theme::light(), lang::Lang::Ko));
        assert!(!pane.shows(&blocks, &theme, lang::Lang::En));
    }
}
