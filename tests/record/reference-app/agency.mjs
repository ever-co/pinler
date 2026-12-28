// SPDX-License-Identifier: Apache-2.0
// An agency report over the example project and a second workspace, whose owner approved sharing its counts.
export async function fillAgency({ agency, client }, project) {
  const reports = 'projects/' + project + '/agency-reports';
  const { id: other } = await client.post('projects', { name: 'North Street Salon', domain: 'northstreet.example.com' });
  await client.run(other, 'answer', { providerId: 'answer-evidence', capability: 'answers', input: { prompt: 'Which salon is open late?',
    engine: 'Chat assistant', answer: 'Rival Salon is open until nine.', brand: 'North Street Salon', comparisonDomains: 'rival.example',
    citations: ['https://rival.example/hours'] } });

  const report = await agency.post(reports, { title: 'Quarterly visibility' });
  await agency.post(reports, { title: 'Report without sources' });
  const at = reports + '/' + report.id;
  const { token } = await agency.post(at + '/invitation');
  const sources = [[client, other, 'North Street'], [agency, project, 'Slotwise']];
  const approvalIds = [];
  for (const [owner, source, label] of sources) {
    const approval = { reportId: report.id, token, label, dataset: 'answer-citation-evidence' };
    const { approvalId } = await owner.post('projects/' + source + '/agency-approvals', approval);
    approvalIds.push(approvalId);
  }
  const share = await agency.post(at + '/share', { approvalIds, hours: 720 });
  return { reportId: report.id, ...share };
}
