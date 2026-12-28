CREATE TABLE "monthly_usage" (
	"tenant" text NOT NULL,
	"month" text NOT NULL,
	"metered_runs" integer DEFAULT 0 NOT NULL,
	CONSTRAINT "monthly_usage_tenant_month_pk" PRIMARY KEY("tenant","month")
);
