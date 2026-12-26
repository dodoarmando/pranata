-- Numbers inside a text order as numbers, so that house 7 comes before house
-- 10. The server's image carries ICU. A new collation that nothing stored
-- depends on, invisible to release N-1 (D-50).
CREATE COLLATION natural_order (provider = icu, locale = 'und-u-kn-true');
