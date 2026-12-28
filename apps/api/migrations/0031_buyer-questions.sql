CREATE TABLE "buyer_question_sets" (
	"project_id" uuid PRIMARY KEY NOT NULL,
	"revision" integer DEFAULT 1 NOT NULL,
	"questions" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"competitors" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "cited_page_checks" (
	"project_id" uuid NOT NULL,
	"page_id" text NOT NULL,
	"url" text NOT NULL,
	"state" text NOT NULL,
	"links_product" boolean NOT NULL,
	"mentions_product" boolean NOT NULL,
	"competitors_linked" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"competitors_mentioned" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"checked_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "cited_page_checks_project_id_page_id_pk" PRIMARY KEY("project_id","page_id")
);
--> statement-breakpoint
ALTER TABLE "buyer_question_sets" ADD CONSTRAINT "buyer_question_sets_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "cited_page_checks" ADD CONSTRAINT "cited_page_checks_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;