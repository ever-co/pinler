// SPDX-License-Identifier: Apache-2.0
// The product of the example workspace, as its owner describes it.
export async function fillProfile(api, project) {
  await api.put('projects/' + project + '/profile', { name: 'Slotwise', kind: 'saas', summary: 'Online booking for small salons.',
    description: 'Slotwise takes salon bookings day and night, asks for a deposit and reminds every client the day before.',
    websiteUrl: 'https://slotwise.example.com/', repositoryUrl: 'https://github.com/slotwise-example/slotwise', license: 'MIT',
    pricing: 'freemium', openSource: true, categories: ['Salon booking', 'Scheduling'] });
}
