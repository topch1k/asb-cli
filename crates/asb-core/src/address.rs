const DLQ_SUFFIX: &str = "/$deadletterqueue";

pub fn queue_address(queue: &str, deadletter: bool) -> String {
    if deadletter {
        format!("{queue}{DLQ_SUFFIX}")
    } else {
        queue.to_string()
    }
}

pub fn subscription_address(topic: &str, subscription: &str, deadletter: bool) -> String {
    let base = format!("{topic}/Subscriptions/{subscription}");
    if deadletter {
        format!("{base}{DLQ_SUFFIX}")
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_address_without_dlq() {
        assert_eq!(queue_address("my-queue", false), "my-queue");
    }

    #[test]
    fn queue_address_with_dlq() {
        assert_eq!(
            queue_address("my-queue", true),
            "my-queue/$deadletterqueue"
        );
    }

    #[test]
    fn subscription_address_without_dlq() {
        assert_eq!(
            subscription_address("my-topic", "my-sub", false),
            "my-topic/Subscriptions/my-sub"
        );
    }

    #[test]
    fn subscription_address_with_dlq() {
        assert_eq!(
            subscription_address("my-topic", "my-sub", true),
            "my-topic/Subscriptions/my-sub/$deadletterqueue"
        );
    }
}
