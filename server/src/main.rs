mod color_parser;
mod named_colors;

use std::collections::HashMap;

use lsp_server::{Connection, ExtractError, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    notification::{DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Notification as _},
    request::DocumentColor,
    ColorInformation, DocumentColorParams, InitializeParams, Range, ServerCapabilities,
    TextDocumentSyncCapability, TextDocumentSyncKind, Uri,
};
use serde_json::Value;

fn main() {

    let (connection, io_threads) = Connection::stdio();

    let server_capabilities = serde_json::to_value(ServerCapabilities {
        color_provider: Some(lsp_types::ColorProviderCapability::Simple(true)),
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        ..Default::default()
    })
    .unwrap();

    let init_params = match connection.initialize(server_capabilities) {
        Ok(it) => it,
        Err(e) => {
            if e.channel_is_disconnected() {
                io_threads.join().ok();
            }
            return;
        }
    };

    main_loop(connection, init_params);
    io_threads.join().ok();
}

struct DocumentState {
    text: String,
    language_id: String,
}

fn main_loop(connection: Connection, init_params: Value) {
    let _params: InitializeParams = serde_json::from_value(init_params).unwrap();

    let mut documents: HashMap<Uri, DocumentState> = HashMap::new();

    for msg in &connection.receiver {
        match msg {
            Message::Request(req) => {
                if connection.handle_shutdown(&req).unwrap_or(false) {
                    return;
                }

                match cast_request::<DocumentColor>(req) {
                    Ok((id, params)) => {
                        let result = handle_document_color(&documents, params);
                        let resp = Response::new_ok(id, result);
                        connection.sender.send(Message::Response(resp)).ok();
                    }
                    Err(ExtractError::MethodMismatch(req)) => {
                        // Unknown request — respond with method not found
                        let resp = Response::new_err(
                            req.id,
                            lsp_server::ErrorCode::MethodNotFound as i32,
                            format!("unknown method: {}", req.method),
                        );
                        connection.sender.send(Message::Response(resp)).ok();
                    }
                    Err(ExtractError::JsonError { .. }) => {}
                }
            }
            Message::Notification(notif) => {
                match notif.method.as_str() {
                    DidOpenTextDocument::METHOD => {
                        if let Ok(params) =
                            cast_notification::<DidOpenTextDocument>(notif.clone())
                        {
                            documents.insert(
                                params.text_document.uri,
                                DocumentState {
                                    text: params.text_document.text,
                                    language_id: params.text_document.language_id,
                                },
                            );
                        }
                    }
                    DidChangeTextDocument::METHOD => {
                        if let Ok(params) =
                            cast_notification::<DidChangeTextDocument>(notif.clone())
                        {
                            if let Some(doc) = documents.get_mut(&params.text_document.uri) {
                                // Full sync: take the last content change
                                if let Some(change) = params.content_changes.into_iter().last()
                                {
                                    doc.text = change.text;
                                }
                            }
                        }
                    }
                    DidCloseTextDocument::METHOD => {
                        if let Ok(params) =
                            cast_notification::<DidCloseTextDocument>(notif.clone())
                        {
                            documents.remove(&params.text_document.uri);
                        }
                    }
                    _ => {}
                }
            }
            Message::Response(_) => {}
        }
    }
}

fn handle_document_color(
    documents: &HashMap<Uri, DocumentState>,
    params: DocumentColorParams,
) -> Vec<ColorInformation> {
    let uri = &params.text_document.uri;
    let doc = match documents.get(uri) {
        Some(doc) => doc,
        None => return Vec::new(),
    };

    let parsed = color_parser::parse_colors(&doc.text, &doc.language_id);

    parsed
        .into_iter()
        .map(|(line, start, end, color)| ColorInformation {
            range: Range {
                start: lsp_types::Position {
                    line,
                    character: start,
                },
                end: lsp_types::Position {
                    line,
                    character: end,
                },
            },
            color,
        })
        .collect()
}

fn cast_request<R>(req: Request) -> Result<(RequestId, R::Params), ExtractError<Request>>
where
    R: lsp_types::request::Request,
    R::Params: serde::de::DeserializeOwned,
{
    req.extract(R::METHOD)
}

fn cast_notification<N>(
    notif: Notification,
) -> Result<N::Params, ExtractError<Notification>>
where
    N: lsp_types::notification::Notification,
    N::Params: serde::de::DeserializeOwned,
{
    notif.extract(N::METHOD)
}
