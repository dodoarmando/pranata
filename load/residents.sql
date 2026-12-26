-- 1,500 synthetic Families with 6,000 Residents for load/residents.sh, on a
-- database that has a Village and the schema of migrations 0035 to 0039: 2,000
-- of them in the Hamlet "Uji Beban 1", the rest in three others. Every number
-- starts with 9998, which no province has and no seed uses. Loaded once, with
-- the owner role; a second load fails on the Hamlets' names. It refuses a
-- database that does not already say that its residents are invented (D-65).
BEGIN;

-- Before anything is written: a real village's database, and an empty one that
-- may become one, take none of this.
DO $$ BEGIN
    IF (SELECT mode FROM population_state) IS DISTINCT FROM 'demo' THEN
        RAISE EXCEPTION 'residents.sql: only for a database that holds invented residents';
    END IF;
END $$;

-- The same names and dates on every load; the ids are new each time.
DO $$ BEGIN PERFORM setseed(0.42); END $$;

-- Four Hamlets with two RWs of four RTs each. RWs are numbered across the
-- Village, from 901.
INSERT INTO region_units (level, name, position)
SELECT 'hamlet', 'Uji Beban ' || h, 900 + h FROM generate_series(1, 4) AS h;
INSERT INTO region_units (level, parent_id, number)
SELECT 'rw', u.id, 900 + (h - 1) * 2 + w
FROM generate_series(1, 4) AS h
CROSS JOIN generate_series(1, 2) AS w
JOIN region_units u ON u.level = 'hamlet' AND u.name = 'Uji Beban ' || h;
INSERT INTO region_units (level, parent_id, number)
SELECT 'rt', rw.id, t
FROM region_units rw
CROSS JOIN generate_series(1, 4) AS t
WHERE rw.level = 'rw' AND rw.number BETWEEN 901 AND 908;

-- Families 1 to 500 live in the first Hamlet, the others take turns in the
-- other three.
CREATE TEMPORARY TABLE load_families ON COMMIT DROP AS
SELECT f AS number,
       gen_random_uuid() AS id,
       CASE WHEN f <= 500 THEN 1 ELSE 2 + f % 3 END AS hamlet,
       date '2026-01-01' - (random() * 9000 + 9500)::int AS head_born
FROM generate_series(1, 1500) AS f;

WITH rts AS (
    SELECT rt.id, h.name AS hamlet,
           row_number() OVER (PARTITION BY h.id ORDER BY rw.number, rt.number) - 1 AS at
    FROM region_units rt
    JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
    JOIN region_units h ON h.id = rw.parent_id
    WHERE rt.level = 'rt'
)
INSERT INTO families (id, card_number, rt_id, address)
SELECT f.id,
       '999801' || to_char(f.head_born, 'DDMMYY') || lpad(f.number::text, 4, '0'),
       rts.id,
       'Jl. Beban ' || f.number
FROM load_families f
JOIN rts ON rts.hamlet = 'Uji Beban ' || f.hamlet AND rts.at = f.number % 8;

-- A head, a wife and two children each. Names are drawn from short lists, the
-- early ones far more often, so that a few hundred full names repeat as they do
-- in a village.
WITH lists AS (
    SELECT ARRAY['Ahmad', 'Budi', 'Slamet', 'Agus', 'Eko', 'Joko', 'Hendra', 'Dedi',
                 'Rizal', 'Wahyu', 'Bambang', 'Irwan', 'Yanto', 'Fajar', 'Sugeng',
                 'Rudi', 'Andi', 'Teguh', 'Heri', 'Darman', 'Suyono', 'Arif',
                 'Ilham', 'Rahmat'] AS male,
           ARRAY['Sri', 'Siti', 'Dewi', 'Ani', 'Rina', 'Wati', 'Yuni', 'Sari',
                 'Lina', 'Ratna', 'Nurul', 'Fitri', 'Indah', 'Maya', 'Endang',
                 'Sumiati', 'Ningsih', 'Kartini', 'Murni', 'Erna', 'Tuti',
                 'Yanti', 'Rini', 'Halimah'] AS female,
           ARRAY['Saputra', 'Wijaya', 'Santoso', 'Hidayat', 'Pratama', 'Siregar',
                 'Kurniawan', 'Nasution', 'Setiawan', 'Maulana', 'Harahap',
                 'Susanto'] AS male_last,
           ARRAY['Lestari', 'Wahyuni', 'Rahayu', 'Wulandari', 'Handayani',
                 'Safitri', 'Anggraini', 'Puspita', 'Astuti', 'Hasanah',
                 'Kusuma', 'Marlina'] AS female_last
), people AS (
    SELECT f.id AS family_id, f.number AS family, p AS position,
           (f.number - 1) * 4 + p AS serial,
           (ARRAY['head', 'wife', 'child', 'child'])[p] AS relationship,
           CASE p WHEN 1 THEN 'male' WHEN 2 THEN 'female'
                ELSE CASE WHEN random() < 0.5 THEN 'male' ELSE 'female' END END AS sex,
           CASE p WHEN 1 THEN f.head_born
                WHEN 2 THEN f.head_born + (random() * 1800)::int
                ELSE date '2025-12-31' - (random() * 6500)::int END AS born
    FROM load_families f
    CROSS JOIN generate_series(1, 4) AS p
), named AS (
    SELECT people.*,
           CASE sex
               WHEN 'male' THEN male[1 + floor(power(random(), 2) * 24)::int]
                   || ' ' || male_last[1 + floor(power(random(), 2) * 12)::int]
               ELSE female[1 + floor(power(random(), 2) * 24)::int]
                   || ' ' || female_last[1 + floor(power(random(), 2) * 12)::int]
           END AS name,
           male[1 + floor(random() * 24)::int] || ' ' || male_last[1 + floor(random() * 12)::int]
               AS father_name,
           female[1 + floor(random() * 24)::int] || ' ' || female_last[1 + floor(random() * 12)::int]
               AS mother_name
    FROM people CROSS JOIN lists
)
INSERT INTO residents (family_id, position, nik, name, sex, relationship, birth_date,
                       birth_place, citizenship, religion, education, occupation,
                       marital_status, reads, father_name, mother_name)
SELECT family_id, position,
       -- The day is raised by 40 for a woman, so that the NIK fits.
       '999802'
           || lpad((date_part('day', born)::int + CASE sex WHEN 'female' THEN 40 ELSE 0 END)::text, 2, '0')
           || to_char(born, 'MMYY')
           || lpad(serial::text, 4, '0'),
       name, sex, relationship, born,
       (ARRAY['Pekanbaru', 'Medan', 'Padang', 'Surakarta', 'Palembang'])[1 + serial % 5],
       'wni',
       CASE WHEN family % 10 = 6 THEN 'protestant' ELSE 'islam' END,
       (ARRAY['none', 'primary', 'junior', 'senior', 'senior', 'bachelor'])[1 + serial % 6],
       (ARRAY[1, 2, 3, 9, 9, 9, 8, 5])[1 + serial % 8],
       CASE WHEN position <= 2 THEN 'married' ELSE 'single' END,
       'al', father_name, mother_name
FROM named;

COMMIT;

-- As autovacuum would after a while, so that the searches are planned for this
-- many rows.
ANALYZE region_units, families, residents;
