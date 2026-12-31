//! Маршруты и описание API в одном месте: что не описано, то и не подключено. Отдаётся в `/api/openapi.json`.

use std::collections::BTreeMap;

use axum::{Router, handler::Handler, routing};
use serde_json::{Map, Value, json};
use utoipa::{
    ToSchema,
    openapi::{RefOr, Schema},
};

use crate::state::AppState;

/// Кто может вызвать.
#[derive(Clone, Copy, PartialEq)]
enum Who {
    Anyone,
    Person,
    Admin,
    Service,
    App,
}
pub struct Doc {
    text: &'static str,
    who: Who,
    takes: Option<Value>,
    gives: Option<Value>,
    schemas: Vec<(String, RefOr<Schema>)>,
}
fn doc(text: &'static str, who: Who) -> Doc {
    Doc { text, who, takes: None, gives: None, schemas: Vec::new() }
}
/// Без входа
pub fn open(text: &'static str) -> Doc {
    doc(text, Who::Anyone)
}
/// Вошедший человек
pub fn person(text: &'static str) -> Doc {
    doc(text, Who::Person)
}
/// Администратор
pub fn admin(text: &'static str) -> Doc {
    doc(text, Who::Admin)
}
/// Сервис с токеном моста
pub fn service(text: &'static str) -> Doc {
    doc(text, Who::Service)
}
/// Клиент OAuth
pub fn app(text: &'static str) -> Doc {
    doc(text, Who::App)
}
impl Doc {
    fn know<T: ToSchema>(&mut self) -> Value {
        T::schemas(&mut self.schemas);
        self.schemas.push((T::name().into_owned(), T::schema()));
        json!({"$ref": format!("#/components/schemas/{}", T::name())})
    }
    pub fn takes<T: ToSchema>(mut self) -> Self {
        self.takes = Some(self.know::<T>());
        self
    }
    pub fn gives<T: ToSchema>(mut self) -> Self {
        self.gives = Some(self.know::<T>());
        self
    }
}

#[derive(Default)]
pub struct Api {
    router: Router<AppState>,
    paths: BTreeMap<String, Map<String, Value>>,
    schemas: BTreeMap<String, Value>,
    tag: &'static str,
}
macro_rules! methods {
    ($($name:ident),*) => {$(
        pub fn $name<H, T>(self, path: &'static str, handler: H, doc: Doc) -> Self
        where
            H: Handler<T, AppState>,
            T: 'static,
        {
            self.add(stringify!($name), path, routing::$name(handler), doc)
        }
    )*};
}
impl Api {
    methods!(get, post, put, patch, delete);

    /// Раздел, к которому относятся следующие маршруты.
    pub fn part(mut self, tag: &'static str) -> Self {
        self.tag = tag;
        self
    }
    fn add(mut self, method: &str, path: &'static str, route: routing::MethodRouter<AppState>, doc: Doc) -> Self {
        for (name, schema) in doc.schemas {
            self.schemas.insert(name, serde_json::to_value(schema).unwrap_or_default());
        }
        let params: Vec<Value> = path
            .split('/')
            .filter_map(|p| p.strip_prefix('{')?.strip_suffix('}'))
            .map(|name| json!({"name": name, "in": "path", "required": true, "schema": {"type": "string"}}))
            .collect();
        let mut op = json!({"tags": [self.tag], "summary": doc.text, "responses": {"2XX": {"description": "Готово"}, "default": {"$ref": "#/components/responses/Error"}}});
        if !params.is_empty() {
            op["parameters"] = Value::Array(params);
        }
        if let Some(schema) = doc.takes {
            op["requestBody"] = json!({"required": true, "content": {"application/json": {"schema": schema}}});
        }
        if let Some(schema) = doc.gives {
            op["responses"]["2XX"]["content"] = json!({"application/json": {"schema": schema}});
        }
        op["security"] = match doc.who {
            Who::Anyone => json!([]),
            Who::Person => json!([{"cookie": []}, {"device": []}]),
            Who::Admin => json!([{"cookie": []}]),
            Who::Service => json!([{"bridge": []}]),
            Who::App => json!([{"client": []}]),
        };
        if doc.who == Who::Admin {
            op["description"] = json!("Только для администратора.");
        }
        self.paths.entry(path.into()).or_default().insert(method.into(), op);
        self.router = self.router.route(path, route);
        self
    }
    /// Маршруты и готовое описание.
    pub fn finish(self) -> (Router<AppState>, Value) {
        let mut schemas = self.schemas;
        schemas.insert(
            "Error".into(),
            json!({"type": "object", "required": ["error"], "properties": {"error": {"type": "object", "required": ["code", "message"],
                "properties": {"code": {"type": "string"}, "message": {"type": "string"}}}}}),
        );
        let docs = json!({
            "openapi": "3.1.0",
            "info": {"title": "DalyHub", "version": env!("CARGO_PKG_VERSION"), "license": {"name": "PolyForm Noncommercial 1.0.0"}},
            "paths": self.paths,
            "components": {
                "schemas": schemas,
                "responses": {"Error": {"description": "Код ошибки постоянный, текст — для человека",
                    "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Error"}}}}},
                "securitySchemes": {
                    "cookie": {"type": "apiKey", "in": "cookie", "name": crate::auth::COOKIE},
                    "device": {"type": "http", "scheme": "bearer", "description": "Токен приложения или телевизора, dhd_…"},
                    "bridge": {"type": "http", "scheme": "bearer", "description": "Токен моста сервиса, dhb_…"},
                    "client": {"type": "http", "scheme": "basic", "description": "client_id и client_secret приложения"},
                }
            }
        });
        (self.router, docs)
    }
}
