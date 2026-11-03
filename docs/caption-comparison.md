# Caption comparison

40 long step titles (11 to 16 words), each model asked 2 times with the app's prompt and checks.

| Model | Passed the checks | Same caption both times | Time for 40 titles |
|---|---|---|---|
| qwen3:4b | 40, 40 of 40 | 39 | 37 s, 30 s |
| qwen3:8b | 39, 39 of 40 | 36 | 53 s, 42 s |
| Apple's on-device model | 40, 40 of 40 | 30 | 24 s, 20 s |

Run 3 November 2026 on an M-series Mac with 16 GB, by
`cargo run -p handoff-export --release --example caption_eval -- scripts/eval/caption-titles.txt docs/caption-comparison.md`.

**Verdict:** all three are good enough for the video's captions, so the model the person already
uses is the right one, with no need to install another.

- **qwen3:8b** keeps the most specifics (Xero, Salesforce, Expensify, cell F42) and is the
  slowest. Its one failed caption, "Flag invoices over 10k pounds", was rightly refused: "10k" is
  not in the title.
- **qwen3:4b** passed every check, is steady from run to run, and is a little vaguer ("Sign in to
  supplier portal" for opening it in Safari).
- **Apple's on-device model** is the fastest and needs nothing installed, but is the least steady
  and the vaguest ("Go to Bills and filter supplier" leaves out Xero and Northwind). Before this
  run it produced no captions at all: it closes its JSON list with `}` instead of `]`, which made
  every reply unreadable. Handoff now mends mismatched brackets in its replies
  (`apple::mend_brackets`), which also guards the guide's own steps written by it.

## Every caption (first run)

Struck through: failed the checks (shown as the model wrote it); the step title then stands in.

| Title | qwen3:4b | qwen3:8b | Apple's on-device model |
|---|---|---|---|
| Open the Acme supplier portal in Safari and sign in with the finance account | Sign in to supplier portal | Open Acme portal in Safari | Open portal and sign in |
| Download all unpaid invoices for March from the portal's Invoices page as a CSV file | Download March unpaid invoices as CSV | Download March invoices as CSV | Download invoices as CSV |
| Open the monthly reconciliation spreadsheet on the shared drive in Excel | Open reconciliation spreadsheet | Open reconciliation spreadsheet | Open spreadsheet on shared drive |
| Copy the invoice totals from the CSV into the Unpaid column of the reconciliation sheet | Copy invoice totals to unpaid column | Copy invoice totals to Unpaid | Copy totals to reconciliation column |
| Check that the total in cell F42 matches the bank statement balance for the month | Verify total matches bank balance | Check F42 matches balance | Verify total matches bank balance |
| Flag any invoice over 10,000 pounds for a second approval by the finance manager | Flag high-value invoices for approval | ~~Flag invoices over 10k pounds~~ | Flag high-value invoices |
| Email the flagged invoices to the finance manager with the subject line Second approval needed | Email flagged invoices for approval | Email flagged invoices to manager | Email flagged invoices to manager |
| Open Xero and go to Business, then Bills to pay, and filter by supplier Northwind | Navigate to Xero Bills to pay | Open Xero and filter Northwind | Go to Bills and filter supplier |
| Select every bill from Northwind that is due this week and click Approve | Approve Northwind bills due this week | Approve Northwind bills due this week | Select bills and approve them |
| Schedule the approved payments for Friday from the main current account | Schedule payments for Friday | Schedule payments for Friday | Schedule payments for Friday |
| Open the HR system Workday and search for the new starter by their employee number | Search new starter in Workday | Search HR system for new starter | Search HR system by employee number |
| Fill in the new starter's start date, manager and cost centre on the Job details page | Fill job details for new starter | Fill in new starter details | Fill in job details |
| Request a laptop and a phone for the new starter through the IT service desk form | Request laptop and phone for new starter | Request laptop and phone for new starter | Submit equipment request form |
| Add the new starter to the Sales Teams channel and the shared Sales mailbox | Add new starter to Sales Teams | Add new starter to Sales Teams | Add starter to teams and mailbox |
| Book the new starter's induction session in the Training calendar for their first Monday | Book induction session for new starter | Book induction session for first Monday | Book induction session for first Monday |
| Open the Zendesk queue for priority tickets and sort them by time waiting | Sort priority tickets by wait time | Open Zendesk priority tickets | Sort tickets by waiting time |
| Reply to the oldest priority ticket using the Delayed delivery macro and set it to Pending | Reply to oldest priority ticket | Reply to oldest priority ticket | Reply to oldest ticket with macro |
| Check the courier tracking page for the order number in the ticket and paste the status | Check courier tracking status | Check courier status and paste | Paste status from tracking page |
| Escalate tickets waiting more than two days to the Tier 2 group with an internal note | Escalate overdue tickets to Tier 2 | Escalate tickets over two days | Escalate tickets over two days |
| Close resolved tickets from yesterday after checking the customer has not replied again | Close resolved tickets from yesterday | Close resolved tickets from yesterday | Close resolved tickets from yesterday |
| Open the warehouse management system and run the Low stock report for all locations | Run low stock report | Run Low stock report in warehouse system | Run low stock report in warehouse |
| Export the Low stock report to Excel and remove the items marked as discontinued | Export low stock report to Excel | Export Low stock report to Excel | Export report and remove discontinued |
| Create purchase orders in the ERP for every item below its reorder level in the report | Create purchase orders below reorder level | Create purchase orders for low stock | Create purchase orders for low stock |
| Send the purchase orders to the suppliers by email using the PO template in Outlook | Send purchase orders via email | Send purchase orders to suppliers | Send purchase orders via email |
| Update the stock planning sheet with the expected delivery dates from the suppliers' replies | Update stock planning with delivery dates | Update stock planning with delivery dates | Update stock planning with delivery dates |
| Log in to the payroll portal and open the payroll run for this month | Open payroll run for this month | Log in to payroll portal | Log into payroll portal and run |
| Import the overtime hours from the timesheet export into the payroll run | Import overtime hours into payroll | Import overtime hours into payroll | Import overtime hours into run |
| Check the payroll variance report for any employee whose pay changed by more than 20 percent | Check payroll variance report | Check payroll variance report | Check variance report for pay changes |
| Approve the payroll run and download the payslips as a single PDF for the records folder | Approve payroll and download payslips | Approve payroll and download payslips | Approve run and download payslips |
| Upload the BACS file from the payroll portal to the bank's bulk payments page | Upload BACS file to bank | Upload BACS file to bank page | Upload BACS file to bank page |
| Open Salesforce and run the Opportunities closing this quarter report for the UK team | Run opportunities report for UK team | Run Opportunities report in Salesforce | Run sales opportunities closing report |
| Update each opportunity's next step and close date from the notes in the weekly sales call | Update opportunity next steps | Update opportunity details from notes | Update opportunity steps and close date |
| Export the forecast to the Quarterly forecast deck in PowerPoint on the third slide | Export forecast to PowerPoint | Export forecast to PowerPoint | Export forecast to deck on third slide |
| Share the updated forecast deck with the sales director in the Leadership Teams channel | Share forecast with sales director | Share forecast with sales director | Share updated deck with sales director |
| Open the vendor contracts folder in SharePoint and find contracts ending in the next 90 days | Find expiring contracts in next 90 days | Find expiring contracts in SharePoint | Find expiring contracts in SharePoint |
| Add each expiring contract to the Renewals tracker with its owner and notice period | Add expiring contracts to renewals tracker | Add contracts to Renewals tracker | Add expiring contracts to tracker |
| Send a renewal reminder to each contract owner using the Renewal reminder email template | Send renewal reminders to owners | Send renewal reminders to owners | Send renewal reminder to owner |
| Check the company credit card statement in Expensify against the receipts submitted this month | Check credit card statement against receipts | Check credit card against receipts | Match card statement with receipts |
| Chase anyone with missing receipts by sending them the Missing receipt reminder in Expensify | Chase missing receipts with reminder | Chase missing receipts in Expensify | Chase missing receipts with reminder |
| Lock the month in the accounting system after the finance manager confirms the close checklist | Lock accounting month | Lock month in accounting system | Lock month in accounting system |
