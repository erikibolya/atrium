CREATE SCHEMA agentatrium;
SET search_path = agentatrium;
CREATE TABLE snapshot(exported_at timestamptz);
CREATE TABLE accounts(id text PRIMARY KEY,email text,display_name text,global_role text,password_hash text);
CREATE TABLE roles(id text PRIMARY KEY,name text);
CREATE TABLE projects(id text PRIMARY KEY,name text,slug text,description text,default_branch text,status text,owner_account_id text,created_at timestamptz);
CREATE TABLE memberships(id text PRIMARY KEY,project_id text,account_id text,role text,can_review boolean);
CREATE TABLE tasks(id text PRIMARY KEY,project_id text,parent_task_id text,title text,description text,acceptance_criteria text,status text,kind text,priority int,role_id text,budget_usd numeric,depends_on_task_ids text[],created_at timestamptz);
CREATE TABLE runs(id text PRIMARY KEY,task_id text,status text,attempt int,summary text,verify_stdout text,started_at timestamptz,ended_at timestamptz,cost_usd numeric,tokens int);
CREATE TABLE run_events(id text PRIMARY KEY,run_id text,type text,payload jsonb,created_at timestamptz);
CREATE TABLE knowledge_documents(id text PRIMARY KEY,project_id text,scope text,role_id text,title text,body text,status text,created_at timestamptz);
CREATE TABLE design_studies(id text PRIMARY KEY,project_id text,task_id text,title text,brief text,status text,variants jsonb,decisions jsonb);
CREATE TABLE artifacts(id text PRIMARY KEY,project_id text,task_id text,run_id text,kind text,mime text,path text,size_bytes int,sha256 text);

\set stamp '2026-10-01T10:00:00Z'
INSERT INTO snapshot VALUES (:'stamp');
INSERT INTO accounts VALUES ('acct-erik','erik@example.test','Example','User','FAKE_HASH'),
  ('acct-martina','martina@example.test','Martina','User','FAKE_OWNER_HASH'),
  ('unmapped','absent@example.test','Absent','User','FAKE_UNMAPPED');
INSERT INTO projects VALUES ('p','History','history','Demo','dev','Active','acct-martina',:'stamp');
INSERT INTO memberships VALUES ('m','p','acct-erik','developer',true),('n','p','unmapped','viewer',false),
  ('o','p','acct-martina','viewer',false);
INSERT INTO roles VALUES ('r','Programmer');
INSERT INTO tasks VALUES ('t','p',null,'Update','token=FAKE_TASK','Test','Done','Implementation',1,'r',12.5,'{}',:'stamp');
INSERT INTO runs VALUES ('run','t','Succeeded',1,'Done','Authorization: Bearer FAKE_RUN',:'stamp',:'stamp',1.25,123);
INSERT INTO run_events VALUES ('e','run','run.log','{"message":"ok","authorization":"FAKE_KEY","labels":{"2":"second","10":"tenth","__proto__":"original","🚀":"launch","\ue000":"private-use"}}',:'stamp');
INSERT INTO knowledge_documents VALUES ('k','p','Project',null,'Guide','Use tests','Active',:'stamp');
INSERT INTO design_studies VALUES ('d','p',null,'Demo','Study','Draft','[]','[]');
INSERT INTO artifacts VALUES ('a','p','t','run','verify_log','text/plain','verify.log',:bytes,:'digest');
CREATE ROLE reader LOGIN;
ALTER ROLE reader SET default_transaction_read_only = on;
GRANT USAGE ON SCHEMA agentatrium TO reader;
GRANT SELECT ON ALL TABLES IN SCHEMA agentatrium TO reader;
REVOKE SELECT ON accounts FROM reader;
GRANT SELECT(id,email,display_name,global_role) ON accounts TO reader;
