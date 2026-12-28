// SPDX-License-Identifier: Apache-2.0
import { AddressCell, CellNote, PrintButton, Report, ReportCounts, ReportSection } from '@ever-pinler/kit-ui';

const longAddress = `https://directory.example.com/tools/${'a-very-long-name-of-a-page-'.repeat(6)}end`;

/** A report with made-up entries, for tests and for people who build one. */
export default function ReportPage() {
  return (
    <Report
      actions={
        <>
          <a href="/kit" link>
            Back to the kit
          </a>
          <PrintButton />
        </>
      }
    >
      <h1 data-kit-gallery>Green Bikes results report</h1>
      <p class="muted">3 entries · generated Dec 14, 2026</p>
      <ReportCounts
        label="Entries by state"
        counts={[
          { id: 'listed', label: 'Listed', count: 2 },
          { id: 'sent', label: 'Sent', count: 1 },
        ]}
      />
      <ReportSection id="site-heading" title="Product site">
        <p>Two pages of the product link to each other.</p>
      </ReportSection>
      <div class="table-scroll">
        <table aria-label="Entries">
          <thead>
            <tr>
              <th>Destination</th>
              <th>State</th>
              <th>Sent by</th>
              <th>First sent</th>
              <th>In this state since</th>
              <th>Last checked</th>
              <th>Address</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>Example Directory</td>
              <td>
                Listed<small>followed link · page may be indexed</small>
              </td>
              <td>Agent</td>
              <td>Dec 8, 2026, 9:02 AM</td>
              <td>Dec 8, 2026, 9:30 AM</td>
              <td>Dec 13, 2026, 6:00 AM</td>
              <AddressCell>
                <a href={longAddress}>{longAddress}</a>
              </AddressCell>
            </tr>
            <tr>
              <td>Example Awards</td>
              <td>Listed</td>
              <td>You</td>
              <td>Dec 9, 2026, 11:15 AM</td>
              <td>Dec 10, 2026, 8:00 AM</td>
              <td>Never</td>
              <AddressCell>
                <a href="https://awards.example.com/green-bikes">https://awards.example.com/green-bikes</a>
                <CellNote>The page answered late at the last check.</CellNote>
              </AddressCell>
            </tr>
            <tr>
              <td>Example News</td>
              <td>Sent</td>
              <td>You</td>
              <td>Dec 12, 2026, 4:45 PM</td>
              <td>Dec 12, 2026, 4:45 PM</td>
              <td>Never</td>
              <AddressCell>None</AddressCell>
            </tr>
          </tbody>
        </table>
      </div>
    </Report>
  );
}
