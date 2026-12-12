use crate::docker::DockerClient;
use axum::response::sse::{Event, KeepAlive, Sse};
use bollard::query_parameters::CreateImageOptionsBuilder;
use futures::StreamExt;
use std::convert::Infallible;
use std::time::Duration;

pub fn sse<S>(stream: S) -> Sse<impl futures::Stream<Item = Result<Event, Infallible>>>
where
    S: futures::Stream<Item = Result<Event, Infallible>> + Send + 'static,
{
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    )
}

pub fn image_pull_stream(
    client: DockerClient,
    image: String,
) -> impl futures::Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        let options = CreateImageOptionsBuilder::default()
            .from_image(&image)
            .build();
        let stream = client.create_image(Some(options), None, None);
        futures::pin_mut!(stream);
        while let Some(item) = stream.next().await {
            match item {
                Ok(info) => {
                    let payload = serde_json::json!({
                        "status": info.status,
                        "id": info.id,
                        "progress_detail": info.progress_detail.map(|detail| serde_json::json!({
                            "current": detail.current,
                            "total": detail.total,
                        })),
                    });
                    yield Ok(Event::default().event("progress").data(payload.to_string()));
                }
                Err(err) => {
                    yield Ok(Event::default().event("error").data(err.to_string()));
                    return;
                }
            }
        }
        yield Ok(Event::default().event("end").data(image));
    }
}
