-- Berkshire's listing was "BRK", a symbol on no exchange, which the code
-- mapped to BRK-B for the SEC and Tiingo; tickers are listings now, so it is
-- BRK-B, the class it trades and is priced as. The foreign keys don't
-- cascade: the listing is copied, its rows moved, the old one deleted.
INSERT INTO listing (ticker, issuer_id, exchange, currency, written_at)
    SELECT 'BRK-B', issuer_id, exchange, currency, written_at FROM listing WHERE ticker = 'BRK'
    ON CONFLICT (ticker) DO NOTHING;
UPDATE price SET ticker = 'BRK-B' WHERE ticker = 'BRK';
UPDATE market SET ticker = 'BRK-B' WHERE ticker = 'BRK';
UPDATE depositary_ratio SET ticker = 'BRK-B' WHERE ticker = 'BRK';
DELETE FROM listing_summary WHERE ticker = 'BRK';
DELETE FROM listing WHERE ticker = 'BRK';
SELECT refresh_listing('BRK-B') WHERE EXISTS (SELECT 1 FROM listing WHERE ticker = 'BRK-B');
