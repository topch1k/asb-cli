use std::collections::HashSet;

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub(super) enum Operation {
    QueueSend,
    QueueReceive,
    QueuePeek,
    QueueInfo,
    TopicSend,
    TopicReceive,
    TopicPeek,
    TopicListSubscriptions,
    TopicInfo,
    TemplateList,
    TemplateShow,
}

impl Operation {
    pub(super) fn title(&self) -> &str {
        match self {
            Self::QueueSend => "Queue › Send",
            Self::QueueReceive => "Queue › Receive",
            Self::QueuePeek => "Queue › Peek",
            Self::QueueInfo => "Queue › Info",
            Self::TopicSend => "Topic › Send",
            Self::TopicReceive => "Topic › Receive",
            Self::TopicPeek => "Topic › Peek",
            Self::TopicListSubscriptions => "Topic › List Subscriptions",
            Self::TopicInfo => "Topic › Info",
            Self::TemplateList => "Template › List",
            Self::TemplateShow => "Template › Show",
        }
    }

    pub(super) fn parent_screen(&self) -> Screen {
        match self {
            Self::QueueSend | Self::QueueReceive | Self::QueuePeek | Self::QueueInfo => {
                Screen::QueueMenu
            }
            Self::TopicSend
            | Self::TopicReceive
            | Self::TopicPeek
            | Self::TopicListSubscriptions
            | Self::TopicInfo => Screen::TopicMenu,
            Self::TemplateList | Self::TemplateShow => Screen::TemplateMenu,
        }
    }
}

// ---------------------------------------------------------------------------
// Operation output
// ---------------------------------------------------------------------------

pub(super) enum OperationOutput {
    Text(String),
    Messages(Vec<String>),
}

// ---------------------------------------------------------------------------
// Screens
// ---------------------------------------------------------------------------

pub(super) enum Screen {
    MainMenu,
    QueueMenu,
    TopicMenu,
    TemplateMenu,
    InputForm(Operation),
    Executing(Operation),
    ResultView {
        text: String,
        is_error: bool,
    },
    MessageListView {
        messages: Vec<String>,
        selected: HashSet<usize>,
        cursor: usize,
        scroll_offset: usize,
    },
}
