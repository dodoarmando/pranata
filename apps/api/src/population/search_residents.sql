-- The Residents that match a filter (D-75), best match first and then by name.
-- A file of its own, so that a test can ask PostgreSQL how it runs exactly
-- this. Every parameter but the state may be NULL, which asks for nothing.
--
-- $1 state, $2 text, $3 a complete number, $4 Hamlet, $5 RW, $6 RT, $7 sex,
-- $8 and $9 age, $10 today, $11 religion, $12 education, $13 occupation,
-- $14 marital status, $15 citizenship, $16 relationship, $17 NIK missing,
-- $18 NIK that does not match
SELECT r.id
FROM residents r
JOIN families f ON f.id = r.family_id
JOIN region_units rt ON rt.id = f.rt_id
LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
WHERE r.state = $1
  -- Whose entry was voided was never here.
  AND NOT r.entry_voided
  -- Close enough, or part of the name as it was typed: `%` and `_` stand for
  -- themselves.
  AND ($2::text IS NULL
       OR pranata_unaccent(lower(r.name)) %> pranata_unaccent(lower($2))
       OR pranata_unaccent(lower(r.name)) LIKE
          '%' || regexp_replace(pranata_unaccent(lower($2)), '([\\%_])', '\\\1', 'g') || '%')
  AND ($3::text IS NULL OR r.nik = $3 OR f.card_number = $3)
  AND ($4::uuid IS NULL OR COALESCE(rw.parent_id, rt.parent_id) = $4)
  AND ($5::uuid IS NULL OR rw.id = $5)
  AND ($6::uuid IS NULL OR rt.id = $6)
  AND ($7::text IS NULL OR r.sex = $7)
  AND ($8::smallint IS NULL
       OR date_part('year', age($10::date::timestamp, r.birth_date::timestamp)) >= $8)
  AND ($9::smallint IS NULL
       OR date_part('year', age($10::date::timestamp, r.birth_date::timestamp)) <= $9)
  AND ($11::text IS NULL OR r.religion = $11)
  AND ($12::text IS NULL OR r.education = $12)
  AND ($13::smallint IS NULL OR r.occupation = $13)
  AND ($14::text IS NULL OR r.marital_status = $14)
  AND ($15::text IS NULL OR r.citizenship = $15)
  AND ($16::text IS NULL OR r.relationship = $16)
  AND (NOT $17::boolean OR r.nik IS NULL)
  AND (NOT $18::boolean OR r.nik_mismatch)
ORDER BY word_similarity(pranata_unaccent(lower($2)), pranata_unaccent(lower(r.name))) DESC,
         lower(r.name), r.id
