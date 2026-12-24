-- Run after CREATE EXTENSION pg_tamil with psql -v pack_dir=/path/to/dist/lexicon-packs.
\set ON_ERROR_STOP on

SELECT tamil_lexicon_init(:'pack_dir', 'open-lite');

DO $$
DECLARE
    first_page jsonb;
    second_page jsonb;
    cursor_key text;
    original_count int := (tamil_lexicon_stats()::jsonb->>'pack_count')::int;
    reload_failed boolean := false;
BEGIN
    first_page := tamil_lexicon_search(chr(2949), 1, false)::jsonb;
    cursor_key := first_page->>'next_cursor';
    IF cursor_key IS NULL THEN
        RAISE EXCEPTION 'Prefix test pack has no second page';
    END IF;
    second_page := tamil_lexicon_search(chr(2949), 1, false, cursor_key)::jsonb;
    IF jsonb_array_length(second_page->'hits') <> 1 OR
       second_page->'hits'->0->>'headword' = first_page->'hits'->0->>'headword' THEN
        RAISE EXCEPTION 'Prefix cursor did not advance';
    END IF;

    first_page := tamil_lexicon_search_english('water', 1)::jsonb;
    cursor_key := first_page->>'next_cursor';
    IF cursor_key IS NULL THEN
        RAISE EXCEPTION 'English test pack has no second page';
    END IF;
    second_page := tamil_lexicon_search_english('water', 1, cursor_key)::jsonb;
    IF jsonb_array_length(second_page->'hits') <> 1 OR
       second_page->'hits'->0->>'headword' = first_page->'hits'->0->>'headword' THEN
        RAISE EXCEPTION 'English cursor did not advance';
    END IF;

    -- The documented defaults must work without naming every argument.
    IF tamil_define(chr(2949)) <> tamil_define(chr(2949), false) OR
       tamil_lexicon_search(chr(2949)) <> tamil_lexicon_search(chr(2949), 25, false) OR
       tamil_lexicon_search(chr(2949), 1) <> tamil_lexicon_search(chr(2949), 1, false) OR
       tamil_lexicon_search_english('water') <> tamil_lexicon_search_english('water', 25) THEN
        RAISE EXCEPTION 'A short call differs from its documented defaults';
    END IF;
    IF (SELECT pronargdefaults FROM pg_proc
        WHERE oid = 'tamil_lexicon_init(text, text)'::regprocedure) <> 2 THEN
        RAISE EXCEPTION 'tamil_lexicon_init lacks its documented defaults';
    END IF;

    IF has_function_privilege('public', 'tamil_lexicon_init(text, text)', 'EXECUTE') THEN
        RAISE EXCEPTION 'Any role can make the server read a path';
    END IF;
    IF NOT has_function_privilege('public', 'tamil_define(text, boolean)', 'EXECUTE') THEN
        RAISE EXCEPTION 'Lookups must stay available to every role';
    END IF;

    BEGIN
        PERFORM tamil_lexicon_init('/__pg_tamil_missing_regression_test_directory__', 'open-lite');
    EXCEPTION WHEN OTHERS THEN
        reload_failed := true;
    END;
    IF NOT reload_failed OR
       (tamil_lexicon_stats()::jsonb->>'pack_count')::int <> original_count THEN
        RAISE EXCEPTION 'Failed reload changed the mounted registry';
    END IF;
END
$$;
