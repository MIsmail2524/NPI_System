-- Optional Urdu names for customers and products, shown and searched next to
-- the English name when a device uses Urdu or both languages.
ALTER TABLE customers ADD COLUMN name_ur text CHECK (length(name_ur) BETWEEN 1 AND 200);
ALTER TABLE products  ADD COLUMN name_ur text CHECK (length(name_ur) BETWEEN 1 AND 200);
