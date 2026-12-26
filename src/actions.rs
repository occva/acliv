use gpui_kit::*;

actions!(
    acliv_desktop,
    [
        OpenSearch,
        OpenSettings,
        CloseModal,
        SelectPrevious,
        SelectNext,
        ToggleSidebar,
        QuitApp
    ]
);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = acliv_desktop, no_json)]
pub(crate) struct OpenMermaid {
    pub(crate) source: SharedString,
}
