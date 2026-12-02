use std::sync::Arc;

use possible_payment::PaymentGateway;
use sqlx::PgPool;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt_secret=[REDACTED_PASSWORD]
    pub payment_gateway: Arc<dyn PaymentGateway>,
}

impl AppState {
    pub fn new(pool: PgPool, payment_gateway: Arc<dyn PaymentGateway>) -> Self {
        let jwt_secret=[REDACTED_PASSWORD]
            std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-me".to_string());
        Self {
            pool,
            jwt_secret,
            payment_gateway,
        }
    }
}
