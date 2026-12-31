SELECT (v->>'id')::uuid AS atrium_id,
       coalesce(v->>'project_id',v->>'id')::uuid AS project_id,
       v-'verify_command'-'repository_url' AS record
FROM jsonb_array_elements($1) v
