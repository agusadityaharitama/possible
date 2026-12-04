use std::sync::Arc;

use possible_payment::PaymentGateway;
use sqlx::PgPool;

use crate::middleware::rate_limiter::RateLimiterState;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt_secret: String,
    pub payment_gateway: Arc<dyn PaymentGateway>,
    pub rate_limiter: RateLimiterState,
}

impl AppState {
    pub fn new(pool: PgPool, payment_gateway: Arc<dyn PaymentGateway>) -> Self {
        let jwt_secret =
            std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-me".to_string());
        Self {
            pool,
            jwt_secret,
            payment_gateway,
            rate_limiter: RateLimiterState::new(),
        }
    }
}
