-- The Families that match a filter (D-75) and that somebody lives in: best
-- match first, then as one walks through the Village. Like
-- `search_residents.sql`, a NULL asks for nothing. `matched_member` is who
-- matched the name best, unless that is the head.
--
-- $1 text, $2 a complete number, $3 Hamlet, $4 RW, $5 RT, $6 without a card
-- number, $7 changed after its RT was ticked
WITH alike AS (
    SELECT family_id, position, name, relationship = 'head' AS leads,
           word_similarity(pranata_unaccent(lower($1)), pranata_unaccent(lower(name)))
               AS likeness
    FROM residents
    WHERE $1::text IS NOT NULL
      AND state = 'active'
      AND (pranata_unaccent(lower(name)) %> pranata_unaccent(lower($1))
           OR pranata_unaccent(lower(name)) LIKE
              '%' || regexp_replace(pranata_unaccent(lower($1)), '([\\%_])', '\\\1', 'g') || '%')
), named AS (
    SELECT family_id, max(likeness) AS likeness,
           (array_agg(CASE WHEN NOT leads THEN name END
                      ORDER BY likeness DESC, leads DESC, position))[1] AS member
    FROM alike
    GROUP BY family_id
)
SELECT f.id, named.member AS "matched_member?"
FROM families f
JOIN region_units rt ON rt.id = f.rt_id
LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
JOIN region_units h ON h.id = COALESCE(rw.parent_id, rt.parent_id)
LEFT JOIN rt_checks c ON c.rt_id = rt.id
LEFT JOIN residents head
    ON head.family_id = f.id AND head.relationship = 'head' AND head.state = 'active'
LEFT JOIN named ON named.family_id = f.id
WHERE EXISTS (SELECT 1 FROM residents r WHERE r.family_id = f.id AND r.state = 'active')
  AND ($1::text IS NULL OR named.family_id IS NOT NULL)
  AND ($2::text IS NULL OR f.card_number = $2
       OR EXISTS (SELECT 1 FROM residents r WHERE r.family_id = f.id AND r.nik = $2))
  AND ($3::uuid IS NULL OR h.id = $3)
  AND ($4::uuid IS NULL OR rw.id = $4)
  AND ($5::uuid IS NULL OR rt.id = $5)
  AND (NOT $6::boolean OR f.card_number IS NULL)
  AND (NOT $7::boolean OR f.updated_at > c.checked_at)
ORDER BY named.likeness DESC, h.position, h.id, rw.number, rt.number,
         lower(f.address) COLLATE natural_order, lower(head.name), f.id
