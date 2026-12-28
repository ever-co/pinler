import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';

export type IntegrationScope = 'read' | 'research';
export type ToolRegistry = Pick<McpServer, 'registerTool'>;

// Discovery mirrors the account-key grants on the research API. The API checks each call again.
const reads = new Set([
  'list_projects', 'get_project', 'list_providers', 'list_runs', 'get_run', 'compare_runs', 'list_briefs', 'list_estimates',
  'get_dashboard', 'compare_answer_cohorts', 'list_watchlist', 'list_actions', 'prepare_keyword_rank_watch',
  'list_reports', 'get_report', 'list_audit_history', 'get_audit_campaign', 'compare_audit_findings',
  'list_research_packs', 'preview_research_pack', 'list_saved_views', 'get_saved_view', 'list_published_content',
  'get_published_content', 'list_workspace_members',
  'list_public_tools', 'get_crawler_identity', 'extract_page_outline', 'extract_sitemap_urls', 'check_canonical', 'check_broken_links',
  'check_robots_txt', 'build_structured_data', 'analyze_readability', 'suggest_titles', 'suggest_meta_descriptions', 'check_keyword_difficulty',
]);
const research = new Set(['estimate_research', 'run_research', 'create_brief', 'run_watch']);

export function toolRegistry(mcp: McpServer, scope?: IntegrationScope): ToolRegistry {
  if (!scope) return mcp;
  const registerTool: ToolRegistry['registerTool'] = (name, config, callback) => {
    const tool = mcp.registerTool(name, config, callback);
    if (!reads.has(name) && !(scope === 'research' && research.has(name))) tool.disable();
    return tool;
  };
  return { registerTool };
}
