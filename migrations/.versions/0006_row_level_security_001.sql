-- Migration 0006: Row-Level Security (tenant isolation)
-- Pola ini diterapkan ke semua tabel yang punya company_id.
-- Backend WAJIB panggil set_tenant_context() di awal setiap request sebelum query lain.

ALTER TABLE companies ENABLE ROW LEVEL SECURITY;
ALTER TABLE outlets ENABLE ROW LEVEL SECURITY;
ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE products ENABLE ROW LEVEL SECURITY;
ALTER TABLE stock_movements ENABLE ROW LEVEL SECURITY;
ALTER TABLE purchase_orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE stock_transfers ENABLE ROW LEVEL SECURITY;
ALTER TABLE customers ENABLE ROW LEVEL SECURITY;
ALTER TABLE transactions ENABLE ROW LEVEL SECURITY;
ALTER TABLE promotions ENABLE ROW LEVEL SECURITY;
ALTER TABLE tax_periods ENABLE ROW LEVEL SECURITY;
ALTER TABLE api_keys ENABLE ROW LEVEL SECURITY;
ALTER TABLE webhook_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_logs ENABLE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation_companies ON companies
    USING (id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_outlets ON outlets
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_users ON users
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_categories ON categories
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_products ON products
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_stock_movements ON stock_movements
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_purchase_orders ON purchase_orders
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_stock_transfers ON stock_transfers
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_customers ON customers
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_transactions ON transactions
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_promotions ON promotions
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_tax_periods ON tax_periods
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_api_keys ON api_keys
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_webhook_events ON webhook_events
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
CREATE POLICY tenant_isolation_audit_logs ON audit_logs
    USING (company_id = current_setting('app.current_company_id', true)::UUID);
