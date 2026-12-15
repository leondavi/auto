#!/usr/bin/env python3
"""Generate the x4_contracts task repository (repo/) and its truth (truth.json). Deterministic.

Procurement reviews twelve supplier contracts (about 30 KB each, mostly
boilerplate) against a six-rule policy before renewal. For each contract the
main agent must find the annual fee in euros and the rules it breaks, set its
status in register.json, and write REVIEW.md by conventions given up front.

What makes a contract hard to read: signed amendments at the end change the
clauses they name (a fee rise that makes a fixed liability cap too low, a data
location moved out of the EU, a payment term shortened, a law clause fixed);
two drafts that were never signed change nothing; fees stated per month count
twelve times, and a one-off onboarding fee doesn't count; and the recitals of
three contracts mention the Supplier's standard terms (seven days, English
law), which don't apply. Numbers are written as words and digits, and the
boilerplate is full of other day counts (cure periods, notices).

The truth (SPECS below, as amended) is written to truth.json; reference.py
re-derives it from the contract text alone, and check.sh grades against it.
"""
import json, os, random, shutil, textwrap

R = random.Random(404)
here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.join(here, "repo")

CUSTOMER = "Northwind Retail B.V."
WORDS = {1: "one", 2: "two", 3: "three", 5: "five", 7: "seven", 10: "ten", 12: "twelve", 14: "fourteen", 15: "fifteen",
         20: "twenty", 24: "twenty-four", 30: "thirty", 36: "thirty-six", 45: "forty-five", 60: "sixty", 72: "seventy-two",
         90: "ninety", 120: "one hundred and twenty", 180: "one hundred and eighty"}
COURTS = {"Ireland": "Dublin", "the Netherlands": "Amsterdam", "England and Wales": "London",
          "the State of New York": "New York County", "Germany": "Frankfurt am Main"}
EU = {"Ireland", "Germany", "the Netherlands", "France", "Finland", "Sweden", "Spain", "Poland", "Austria"}


def n(k):
    return f"{WORDS[k]} ({k})"


def eur(x):
    return f"EUR {x:,}"


# name: (legal name, base terms, signed amendments [(changes)], draft amendments [(changes)], recital distractor)
# terms: fee (amount, "year"|"month"), pay (days), renew (notice days or None), loc (city, country),
#        cap ("x", k) | ("eur", amount) | ("none",), conv (who, days) | None, law
SPECS = {
    "aurora_analytics": ("Aurora Analytics Ltd", dict(fee=(96000, "year"), pay=30, renew=60, loc=("Dublin", "Ireland"), cap=("x", 2),
                          conv=("Customer", 30), law="Ireland"), [], [], True),
    "bluepeak_hosting": ("BluePeak Hosting GmbH", dict(fee=(14500, "month"), pay=45, renew=90, loc=("Frankfurt", "Germany"),
                          cap=("eur", 400000), conv=("Customer", 90), law="the Netherlands"),
                         [dict(loc=("Ashburn, Virginia", "United States"))], [], False),
    "cedar_payroll": ("Cedar Payroll Services B.V.", dict(fee=(58000, "year"), pay=14, renew=30, loc=("Amsterdam", "the Netherlands"),
                       cap=("x", 3), conv=("Customer", 60), law="Ireland"), [dict(pay=30)], [], False),
    "delta_print": ("Delta Print & Mail Ltd", dict(fee=(22000, "year"), pay=30, renew=None, loc=("Lyon", "France"), cap=("x", 1),
                     conv=("Customer", 30), law="England and Wales"), [], [], False),
    "ember_security": ("Ember Security Oy", dict(fee=(130000, "year"), pay=60, renew=120, loc=("Helsinki", "Finland"),
                        cap=("eur", 300000), conv=("Customer", 90), law="Ireland"), [dict(fee=(160000, "year"))], [], False),
    "fjord_cloud": ("Fjord Cloud AB", dict(fee=(9800, "month"), pay=30, renew=90, loc=("Stockholm", "Sweden"), cap=("none",),
                     conv=("Supplier", 30), law="the Netherlands"), [], [dict(conv=("Customer", 60))], False),
    "granite_legal": ("Granite Legal Research Inc.", dict(fee=(41000, "year"), pay=20, renew=None, loc=("Dublin", "Ireland"),
                       cap=("x", 2), conv=None, law="the State of New York"),
                      [dict(law="Ireland"), dict(conv=("Customer", 90))], [], False),
    "harbor_freight": ("Harbor Freight Partners Pte. Ltd.", dict(fee=(75000, "year"), pay=30, renew=60, loc=("Singapore", "Singapore"),
                        cap=("x", 2), conv=("Customer", 45), law="Ireland"), [dict(fee=(7000, "month"))], [], False),
    "ion_telecom": ("Ion Telecom S.L.", dict(fee=(21000, "month"), pay=45, renew=180, loc=("Madrid", "Spain"), cap=("eur", 450000),
                     conv=("Customer", 60), law="Germany"), [dict(renew=90)], [], False),
    "juniper_hr": ("Juniper HR Software Sp. z o.o.", dict(fee=(66000, "year"), pay=30, renew=90, loc=("Warsaw", "Poland"), cap=("x", 2),
                    conv=("Customer", 120), law="the Netherlands"), [], [dict(conv=("Customer", 60))], True),
    "kestrel_cdn": ("Kestrel CDN Ltd", dict(fee=(210000, "year"), pay=30, renew=30, loc=("Mumbai", "India"), cap=("x", 2),
                     conv=("Customer", 30), law="Ireland"), [dict(loc=("Paris", "France")), dict(pay=15)], [], False),
    "lumen_facilities": ("Lumen Facilities GmbH", dict(fee=(38500, "year"), pay=60, renew=None, loc=("Vienna", "Austria"),
                          cap=("eur", 80000), conv=("Customer", 90), law="Ireland"), [], [], True),
}
ONE_OFF = {"bluepeak_hosting": 12000, "ember_security": 5000, "ion_telecom": 25000, "lumen_facilities": 3500}


def final_terms(base, amendments):
    t = dict(base)
    for a in amendments:
        t.update(a)
    return t


def annual(fee):
    amount, per = fee
    return amount * 12 if per == "month" else amount


def violations(t):
    fee = annual(t["fee"])
    v = []
    cap = t["cap"]
    if (cap[0] == "x" and cap[1] < 2) or (cap[0] == "eur" and cap[1] < 2 * fee): v.append("P1")
    if t["pay"] < 30: v.append("P2")
    if t["renew"] is not None and t["renew"] > 90: v.append("P3")
    if t["loc"][1] not in EU: v.append("P4")
    if t["law"] not in ("Ireland", "the Netherlands"): v.append("P5")
    if t["conv"] is None or t["conv"][0] != "Customer" or t["conv"][1] > 90: v.append("P6")
    return v


# ---- the clause texts that carry the terms ----

def s_pay(t):
    return f"Invoices are payable within {n(t['pay'])} days of receipt of a valid invoice."


def s_renew(t):
    if t["renew"] is None:
        return ("This Agreement does not renew automatically. It expires at the end of the Initial Term unless the parties "
                "agree in writing to extend it.")
    return (f"At the end of the Initial Term this Agreement renews automatically for successive periods of {n(12)} months "
            f"(each a \"Renewal Term\") unless either party gives written notice of non-renewal at least {n(t['renew'])} days "
            f"before the end of the then-current term.")


def s_loc(t):
    return f"The Supplier shall store and process Customer Data only in data centres located in {t['loc'][0]}, {t['loc'][1]}." \
        if t["loc"][0] != t["loc"][1] else \
        f"The Supplier shall store and process Customer Data only in data centres located in {t['loc'][0]}."


def s_cap(t, num):
    cap = t["cap"]
    if cap[0] == "none":
        return f"Subject to clause {num}.1, the Supplier's liability arising out of or in connection with this Agreement is not limited."
    limit = f"{n(cap[1])} times the annual fees payable under this Agreement" if cap[0] == "x" else eur(cap[1])
    return (f"Subject to clause {num}.1, the Supplier's total aggregate liability arising out of or in connection with this "
            f"Agreement, whether in contract, tort (including negligence) or otherwise, shall not exceed {limit}.")


def s_conv(t):
    c = t["conv"]
    if c is None:
        return "Neither party may terminate this Agreement for convenience."
    return f"The {c[0]} may terminate this Agreement for convenience on {n(c[1])} days' written notice to the other party."


def s_law(t):
    return (f"This Agreement and any dispute or claim arising out of or in connection with it are governed by the laws of "
            f"{t['law']}.")


def s_court(t):
    return f"The courts of {COURTS[t['law']]} have exclusive jurisdiction to settle any such dispute or claim."


def s_fee(t):
    amount, per = t["fee"]
    if per == "month":
        return f"The Customer shall pay a monthly fee of {eur(amount)}, invoiced monthly in arrears."
    return f"The Customer shall pay an annual fee of {eur(amount)}, invoiced yearly in advance."


# ---- boilerplate ----

DEFINITIONS = [
    ("Affiliate", "any entity that directly or indirectly controls, is controlled by, or is under common control with a party, where control means ownership of more than half of the voting rights"),
    ("Applicable Law", "all laws, regulations, binding codes of practice and guidance of any regulator that apply to a party or to the Services from time to time"),
    ("Business Day", "a day other than a Saturday, Sunday or public holiday in the place where the Customer has its registered office"),
    ("Change", "any change to the scope, specification, timing or price of the Services agreed under the change control procedure"),
    ("Confidential Information", "all information of a confidential nature disclosed by or on behalf of a party, in any form, including information about its business, customers, suppliers, products, plans and personnel"),
    ("Customer Data", "all data, including personal data, that the Customer or its users provide to the Supplier or that the Supplier generates, collects or processes on the Customer's behalf in providing the Services"),
    ("Deliverables", "all documents, reports, software and other materials that the Supplier provides to the Customer as part of the Services"),
    ("Effective Date", "the date on which this Agreement has been signed by both parties"),
    ("Good Industry Practice", "the degree of skill, care, prudence and foresight that would reasonably be expected from a skilled and experienced supplier of services similar to the Services"),
    ("Intellectual Property Rights", "patents, rights in inventions, copyright and related rights, trade marks, rights in designs, rights in computer software, database rights, rights in confidential information and all similar rights anywhere in the world"),
    ("Personnel", "the employees, agents, consultants and contractors of a party or of its subcontractors who take part in performing this Agreement"),
    ("Security Incident", "any actual or reasonably suspected unauthorised access to, or loss, disclosure or alteration of, Customer Data"),
    ("Service Credits", "the credits against the Fees described in Schedule A, payable when the Supplier misses a Service Level"),
    ("Service Levels", "the levels of performance for the Services set out in Schedule A"),
    ("Services", "the services described in the Order Form and in Schedule A, as changed from time to time under this Agreement"),
    ("Subprocessor", "any third party appointed by the Supplier to process Customer Data on behalf of the Customer"),
    ("Term", "the Initial Term together with any Renewal Terms"),
    ("Third-Party Software", "software licensed to the Supplier by a third party and used to provide the Services"),
    ("Users", "the employees and contractors of the Customer and its Affiliates who are authorised to use the Services"),
    ("Working Hours", "09:00 to 17:30 on a Business Day, in the time zone of the Customer's registered office"),
]

BOILER = {
    "Services": [
        "The Supplier shall provide the Services to the Customer from the Effective Date in accordance with this Agreement, the Service Levels and Good Industry Practice.",
        "The Supplier shall provide the Services using appropriately experienced, qualified and trained Personnel, and shall ensure that there are sufficient Personnel to perform the Services in accordance with this Agreement.",
        "The Supplier shall comply with the Customer's reasonable site rules and information security policies notified to it in writing when its Personnel are on the Customer's premises or have access to the Customer's systems.",
        "The Supplier shall obtain and maintain all licences and consents required for the provision of the Services and shall comply with all Applicable Law.",
        "The Supplier shall not make any change to the way it provides the Services that would reasonably be expected to have an adverse effect on the Services or on the Customer without the Customer's prior written approval.",
        "The Supplier shall provide the Customer with such information about the Services as the Customer may reasonably request from time to time, within {d10} Business Days of the request.",
        "Where the Supplier becomes aware of any matter that may prevent it from meeting its obligations, it shall notify the Customer promptly, describe the matter and its likely effect, and propose steps to minimise that effect.",
    ],
    "Supplier Personnel": [
        "The Supplier shall appoint a named account manager who shall be the Customer's primary contact for all matters relating to this Agreement and who shall have authority to make decisions on the Supplier's behalf.",
        "The Supplier shall not replace any key Personnel named in the Order Form without the Customer's prior written consent, which shall not be unreasonably withheld, except in the case of illness, resignation or termination of employment.",
        "The Customer may, acting reasonably, require the Supplier to remove any of its Personnel from the provision of the Services, and the Supplier shall promptly provide a suitably qualified replacement at no extra cost.",
        "The Supplier shall ensure that all Personnel have passed background checks appropriate to their role before they are given access to the Customer's systems or Customer Data.",
        "The Supplier is responsible for the acts and omissions of its Personnel as if they were its own acts and omissions.",
        "Neither party shall, during the Term and for {d12} months afterwards, solicit for employment any of the other party's Personnel who were directly involved in the Services, except through general advertising not aimed at them.",
    ],
    "Governance and Reporting": [
        "The parties shall hold service review meetings at least once each calendar quarter, or more often if either party reasonably requests, to review the performance of the Services against the Service Levels.",
        "The Supplier shall provide a written performance report to the Customer within {d10} Business Days after the end of each month, showing its performance against each Service Level and any Service Credits due.",
        "Each party shall nominate a representative with authority to resolve operational issues, and shall notify the other party of any change to that representative in writing.",
        "Any issue that the representatives cannot resolve within {d10} Business Days shall be escalated to a senior executive of each party, who shall meet within a further {d10} Business Days to try to resolve it in good faith.",
        "The Supplier shall keep complete and accurate records of the Services performed and of all Fees invoiced, and shall retain those records for at least six years after the end of the Term.",
    ],
    "Change Control": [
        "Either party may request a Change by written notice describing the Change in reasonable detail. The Supplier shall, within {d10} Business Days of a request, provide a written impact assessment setting out the effect of the Change on the Services, the Service Levels and the Fees.",
        "No Change shall take effect until it has been agreed in writing and signed by an authorised representative of each party.",
        "The Supplier shall not be entitled to charge for preparing an impact assessment, and shall not refuse a Change requested by the Customer where the Change is reasonable and technically feasible.",
        "Until a Change has been agreed, the Supplier shall continue to perform the Services in accordance with this Agreement as if the Change had not been requested.",
        "Where a Change is required by a change in Applicable Law, the parties shall agree the Change promptly and neither party shall unreasonably delay its agreement.",
    ],
    "Confidentiality": [
        "Each party shall keep the other party's Confidential Information confidential and shall not use it except for the purpose of performing its obligations or exercising its rights under this Agreement.",
        "Each party may disclose the other party's Confidential Information to its Personnel and professional advisers who need to know it for that purpose, provided that it ensures they comply with this clause as if they were a party.",
        "The obligations in this clause do not apply to information that is or becomes publicly available other than through a breach of this Agreement, that was lawfully in the receiving party's possession before disclosure, or that is independently developed by the receiving party.",
        "A party may disclose Confidential Information to the extent required by law, by any governmental or regulatory authority or by a court of competent jurisdiction, provided that, where it is lawful to do so, it gives the other party as much notice of the disclosure as possible.",
        "On termination or expiry of this Agreement, each party shall, at the other party's request, return or destroy the other party's Confidential Information, except to the extent that it is required to retain it by law.",
        "The obligations in this clause continue for {d5} years after the end of the Term.",
    ],
    "Data Protection": [
        "Each party shall comply with its obligations under the General Data Protection Regulation (EU) 2016/679 and all other Applicable Law relating to personal data.",
        "The Supplier shall process Customer Data only on the documented instructions of the Customer and only to the extent necessary to provide the Services.",
        "The Supplier shall implement and maintain the technical and organisational measures set out in Schedule C to protect Customer Data against unauthorised or unlawful processing and against accidental loss, destruction or damage.",
        "The Supplier shall notify the Customer without undue delay, and in any event within {h72} hours, after becoming aware of a Security Incident, and shall give the Customer all information and assistance it reasonably requires in relation to it.",
        "The Supplier shall not appoint any Subprocessor without the Customer's prior written consent, and shall impose on each Subprocessor data protection obligations no less protective than those in this Agreement.",
        "The Supplier shall assist the Customer, at no extra charge, in responding to requests from data subjects exercising their rights and in carrying out data protection impact assessments.",
    ],
    "Warranties": [
        "Each party warrants that it has full power and authority to enter into and perform this Agreement, and that this Agreement has been executed by its duly authorised representative.",
        "The Supplier warrants that the Services will be performed with reasonable skill and care, in accordance with Good Industry Practice and in accordance with the Service Levels.",
        "The Supplier warrants that the Deliverables will not infringe the Intellectual Property Rights of any third party, and that it will not introduce any virus or other malicious code into the Customer's systems.",
        "The Supplier warrants that it holds, and will maintain throughout the Term, all certifications listed in Schedule C, and will notify the Customer promptly if any of them lapses or is withdrawn.",
        "Except as expressly set out in this Agreement, all warranties, conditions and other terms implied by statute or common law are excluded to the fullest extent permitted by law.",
    ],
    "Intellectual Property": [
        "Each party retains all Intellectual Property Rights that it owned before the Effective Date or that it develops independently of this Agreement.",
        "All Intellectual Property Rights in the Deliverables created specifically for the Customer vest in the Customer on creation, and the Supplier hereby assigns them to the Customer with full title guarantee.",
        "The Supplier grants the Customer and its Affiliates a non-exclusive, royalty-free licence, for the Term, to use any of the Supplier's pre-existing materials incorporated in the Deliverables to the extent necessary to receive the benefit of the Services.",
        "The Supplier shall indemnify the Customer against all losses, damages, costs and expenses arising from any claim that the Services or the Deliverables infringe the Intellectual Property Rights of a third party.",
        "If any claim of infringement is made or is likely to be made, the Supplier shall at its own cost procure the right for the Customer to continue using the affected item, or modify or replace it so that it is no longer infringing without reducing its functionality.",
    ],
    "Insurance": [
        "The Supplier shall maintain in force, with a reputable insurer, professional indemnity insurance, public liability insurance and cyber insurance, each with a limit of indemnity appropriate to the Services.",
        "The Supplier shall provide the Customer with evidence of its insurance on request, and shall notify the Customer promptly of any cancellation of, or material change to, any of its policies.",
        "The Supplier's insurance does not limit its liability under this Agreement.",
        "The Supplier shall not do anything that would invalidate any of its insurance policies or entitle the insurer to refuse a claim.",
    ],
    "Audit": [
        "The Supplier shall allow the Customer, its auditors and any regulator with authority over the Customer to audit the Supplier's compliance with this Agreement, on reasonable notice and during Working Hours.",
        "The Customer may carry out no more than one audit in any twelve-month period, except where a previous audit has found a material breach or where a regulator requires it.",
        "The Supplier shall give the auditors access to its premises, Personnel, systems and records as they reasonably require, and shall promptly remedy any breach that an audit finds.",
        "Each party shall bear its own costs of an audit, except that the Supplier shall reimburse the Customer's reasonable costs where an audit finds a material breach or an overcharge of more than five percent of the Fees for the audited period.",
    ],
    "Subcontracting": [
        "The Supplier shall not subcontract any of its obligations under this Agreement without the Customer's prior written consent.",
        "Where the Supplier subcontracts any of its obligations, it remains responsible for all acts and omissions of its subcontractors as if they were its own.",
        "The Supplier shall ensure that each subcontract contains terms no less protective of the Customer than those of this Agreement, including terms on confidentiality, data protection and audit.",
        "The Supplier shall pay its subcontractors within {d30} days of receiving a valid invoice from them.",
    ],
    "Anti-Bribery and Compliance": [
        "Each party shall comply with all Applicable Law relating to anti-bribery and anti-corruption, and shall not engage in any activity that would constitute an offence under any such law.",
        "The Supplier shall comply with the Customer's supplier code of conduct, as provided to it from time to time, and shall take reasonable steps to ensure that there is no modern slavery or human trafficking in its supply chains.",
        "The Supplier shall promptly report to the Customer any request or demand for any undue financial or other advantage received by it in connection with this Agreement.",
        "Breach of this clause is a material breach of this Agreement that is not capable of remedy.",
    ],
    "Force Majeure": [
        "Neither party is liable for any failure or delay in performing its obligations to the extent that it is caused by an event beyond its reasonable control, including fire, flood, war, terrorism, epidemic, government action or a failure of a public utility (a \"Force Majeure Event\").",
        "A party affected by a Force Majeure Event shall notify the other party promptly, shall use all reasonable efforts to mitigate its effect, and shall resume performance as soon as reasonably possible.",
        "A Force Majeure Event does not excuse the Supplier from performing its business continuity and disaster recovery obligations under Schedule C.",
        "If a Force Majeure Event prevents the Supplier from providing all or a substantial part of the Services for more than {d30} consecutive days, the Customer may terminate this Agreement immediately by written notice.",
    ],
    "Notices": [
        "Any notice under this Agreement shall be in writing and delivered by hand, by pre-paid recorded delivery or by email to the address of the other party set out in the Order Form, or to such other address as it may notify.",
        "A notice is deemed received, if delivered by hand, at the time of delivery; if sent by recorded delivery, at 09:00 on the second Business Day after posting; and if sent by email, at the time of transmission, or, if that is outside Working Hours, when Working Hours next begin.",
        "This clause does not apply to the service of any proceedings or other documents in any legal action.",
    ],
    "Assignment": [
        "Neither party may assign, transfer or otherwise deal with any of its rights or obligations under this Agreement without the other party's prior written consent, which shall not be unreasonably withheld.",
        "The Customer may assign or transfer this Agreement to any of its Affiliates, or to a successor to all or substantially all of its business, on written notice to the Supplier.",
        "The Supplier shall notify the Customer promptly of any change of control of the Supplier.",
    ],
    "General": [
        "This Agreement, together with its schedules and the Order Form, constitutes the entire agreement between the parties and supersedes all previous agreements, arrangements and understandings between them relating to its subject matter.",
        "Each party acknowledges that in entering into this Agreement it does not rely on any statement, representation, assurance or warranty that is not set out in this Agreement.",
        "No variation of this Agreement is effective unless it is in writing and signed by an authorised representative of each party.",
        "A failure or delay by a party to exercise any right or remedy does not waive that or any other right or remedy, nor does it prevent or restrict the further exercise of that or any other right or remedy.",
        "If any provision of this Agreement is found to be invalid or unenforceable, it shall be modified to the minimum extent necessary to make it valid and enforceable, and the validity and enforceability of the rest of this Agreement are not affected.",
        "Nothing in this Agreement creates a partnership, joint venture or agency relationship between the parties, and neither party has authority to bind the other.",
        "This Agreement may be executed in any number of counterparts, each of which is an original and all of which together constitute one agreement.",
        "A person who is not a party to this Agreement has no right to enforce any of its terms.",
    ],
}
OPTIONAL = ["Supplier Personnel", "Governance and Reporting", "Change Control", "Insurance", "Audit", "Subcontracting",
            "Anti-Bribery and Compliance"]

SLA = [("Availability of the production service", "99.9% per month"), ("Availability of the reporting service", "99.5% per month"),
       ("Response to a Priority 1 incident", "15 minutes"), ("Resolution of a Priority 1 incident", "4 hours"),
       ("Response to a Priority 2 incident", "1 hour"), ("Resolution of a Priority 2 incident", "1 Business Day"),
       ("Response to a Priority 3 incident", "4 Working Hours"), ("Resolution of a Priority 3 incident", "5 Business Days"),
       ("Response to a service request", "1 Business Day"), ("Completion of a standard service request", "3 Business Days"),
       ("Restore of a backup on request", "8 hours"), ("Recovery point objective", "1 hour"), ("Recovery time objective", "4 hours"),
       ("Notification of planned maintenance", "5 Business Days in advance"), ("Planned maintenance window", "Sundays 01:00-05:00"),
       ("Delivery of the monthly performance report", "10 Business Days after month end"),
       ("Patching of critical vulnerabilities", "72 hours"), ("Patching of high vulnerabilities", "14 days"),
       ("Answering of support calls", "90% within 60 seconds"), ("First-contact resolution of support calls", "70%"),
       ("Accuracy of invoices", "100%"), ("Customer satisfaction score", "at least 4.0 out of 5"),
       ("Onboarding of a new User", "1 Business Day"), ("Offboarding of a leaving User", "4 Working Hours")]

SECURITY = ["Encryption of Customer Data at rest with AES-256 or stronger", "Encryption of Customer Data in transit with TLS 1.2 or later",
            "Multi-factor authentication for all administrative access", "Role-based access control, reviewed every quarter",
            "Logging of all access to Customer Data, kept for at least twelve months", "Annual penetration test by an independent tester",
            "Vulnerability scanning of all internet-facing systems at least weekly", "ISO/IEC 27001 certification of the services",
            "SOC 2 Type II report, renewed every year", "Secure software development life cycle with code review",
            "Separation of development, test and production environments", "Daily backups, tested by a restore at least quarterly",
            "Business continuity and disaster recovery plan, tested every year", "Security awareness training for all Personnel every year",
            "Background checks on all Personnel with access to Customer Data", "Endpoint protection on all Supplier devices",
            "Secure deletion of Customer Data at the end of the Term, with a certificate of deletion",
            "Physical access control and CCTV at every data centre", "Incident response plan with named responders",
            "Change management for all changes to production systems", "Network segmentation and firewalls between environments",
            "Data loss prevention controls on email and removable media"]


def fill(text):
    return (text.replace("{d10}", n(10)).replace("{d12}", n(12)).replace("{d5}", n(5)).replace("{d30}", n(30))
            .replace("{h72}", n(72)))


def section(num, title, sentences):
    out = [f"## {num}. {title}\n"]
    for i, s in enumerate(sentences, 1):
        out.append(f"{num}.{i} {fill(s)}\n")
    return "\n".join(out) + "\n"


def pick(title, k=None):
    pool = BOILER[title]
    k = k or len(pool)
    idx = sorted(R.sample(range(len(pool)), min(k, len(pool))))
    return [pool[i] for i in idx]


def contract(name, legal, base, signed, drafts, recital_trap):
    t = base
    short = legal.split()[0]
    initial = R.choice([24, 36])
    ref = f"MSA-2025-{R.randint(100, 999)}"
    signed_on = f"2025-{R.randint(1, 9):02d}-{R.randint(1, 28):02d}"
    L = [f"# Master Services Agreement\n",
         f"Reference: {ref}. Signed on {signed_on}.\n",
         f"This Master Services Agreement is made between {CUSTOMER}, a company registered in the Netherlands (the \"Customer\"), "
         f"and {legal} (the \"Supplier\"; {short} in the schedules).\n",
         "## Recitals\n"]
    rec = [f"The Supplier carries on the business of providing {R.choice(['managed', 'outsourced', 'specialist', 'hosted'])} services "
           f"and has represented that it has the skills, resources and experience to provide the Services.",
           "The Customer wishes to appoint the Supplier to provide the Services, and the Supplier has agreed to provide them, on the terms of this Agreement.",
           "The Customer selected the Supplier after a competitive tender, and the Supplier's tender response forms part of the Order Form only where this Agreement expressly says so."]
    if recital_trap:
        rec.append("The Supplier's standard terms of business, including their payment term of seven (7) days and their choice of "
                   "the laws of England and Wales, do not apply to this Agreement.")
    for letter, s in zip("ABCDE", rec):
        L.append(f"{letter}. {s}\n")
    L.append("")
    sec = 1
    defs = sorted(R.sample(DEFINITIONS, R.randint(15, 20)))
    L.append(section(sec, "Definitions and Interpretation",
                     [f"In this Agreement, \"{k}\" means {v}." for k, v in defs] +
                     ["Clause, schedule and paragraph headings do not affect the interpretation of this Agreement.",
                      "Words in the singular include the plural and the other way round, and a reference to a statute is a reference to it as amended or re-enacted from time to time."]))
    sec += 1
    L.append(section(sec, "Services", pick("Services", R.randint(5, 7)))); sec += 1
    term = [f"This Agreement starts on the Effective Date and continues for an initial term of {n(initial)} months (the \"Initial Term\").",
            s_renew(t),
            "Any notice of non-renewal shall be given in accordance with the clause on notices, and shall be effective only if received by the other party within the period stated above."]
    renew_clause = f"{sec}.2"
    L.append(section(sec, "Term and Renewal", term)); sec += 1
    opt = R.sample(OPTIONAL, 5)
    for title in opt[:2]:
        L.append(section(sec, title, pick(title))); sec += 1
    pay_clause = f"{sec}.2"
    L.append(section(sec, "Fees and Payment", [
        "In consideration of the Services the Customer shall pay the fees set out in Schedule B (the \"Fees\"). The Fees are exclusive of value added tax, which the Customer shall pay at the applicable rate on receipt of a valid invoice.",
        s_pay(t),
        "If the Customer disputes any part of an invoice in good faith, it shall notify the Supplier within ten (10) Business Days of receipt, pay the undisputed part, and the parties shall resolve the dispute under the clause on governance.",
        "If the Customer fails to pay an undisputed amount by its due date, the Supplier may charge interest on it at two percent a year above the base rate of the European Central Bank, from the due date until payment.",
        "The Supplier shall not suspend the Services because of any late payment unless the amount is undisputed and remains unpaid sixty (60) days after the Customer has received a written reminder.",
        "All amounts payable by the Supplier under this Agreement, including Service Credits, may be set off by the Customer against the Fees."])); sec += 1
    L.append(section(sec, "Confidentiality", pick("Confidentiality"))); sec += 1
    dp = pick("Data Protection")
    dp.insert(2, s_loc(t))
    loc_clause = f"{sec}.3"
    L.append(section(sec, "Data Protection", dp)); sec += 1
    for title in opt[2:4]:
        L.append(section(sec, title, pick(title))); sec += 1
    L.append(section(sec, "Warranties", pick("Warranties"))); sec += 1
    L.append(section(sec, "Intellectual Property", pick("Intellectual Property"))); sec += 1
    cap_clause = f"{sec}.2"
    L.append(section(sec, "Limitation of Liability", [
        "Nothing in this Agreement limits or excludes either party's liability for death or personal injury caused by its negligence, for fraud or fraudulent misrepresentation, for breach of the clauses on confidentiality or data protection, or for any other liability that cannot be limited or excluded by law.",
        s_cap(t, sec),
        "Subject to clause {0}.1, neither party is liable to the other for any loss of profits, loss of business, loss of goodwill or any indirect or consequential loss arising under or in connection with this Agreement.".format(sec),
        "Subject to clause {0}.1, the Customer's total aggregate liability arising under or in connection with this Agreement shall not exceed the Fees paid in the {1} months before the event giving rise to the claim.".format(sec, n(12)),
        "Service Credits are a price adjustment reflecting the reduced value of the Services and are not an exclusive remedy."])); sec += 1
    conv_clause = f"{sec}.3"
    L.append(section(sec, "Termination", [
        "Either party may terminate this Agreement with immediate effect by written notice if the other party commits a material breach of this Agreement which is irremediable or, if remediable, is not remedied within thirty (30) days of written notice requiring it to be remedied.",
        "Either party may terminate this Agreement with immediate effect by written notice if the other party becomes insolvent, enters into any arrangement with its creditors, has an administrator, receiver or liquidator appointed, or ceases to carry on business.",
        s_conv(t),
        "On termination or expiry of this Agreement for any reason, the Supplier shall provide such assistance as the Customer reasonably requires to transfer the Services to the Customer or to a replacement supplier, for up to six months, at the rates in Schedule B.",
        "Termination or expiry of this Agreement does not affect any rights, remedies, obligations or liabilities of the parties that have accrued up to the date of termination or expiry."])); sec += 1
    L.append(section(sec, opt[4], pick(opt[4]))); sec += 1
    for title in ["Force Majeure", "Notices", "Assignment", "General"]:
        L.append(section(sec, title, pick(title))); sec += 1
    law_clause = f"{sec}.1"
    L.append(section(sec, "Governing Law and Jurisdiction", [s_law(t), s_court(t)])); sec += 1

    L.append("## Schedule A. Service Levels\n")
    L.append(f"A.1 {short} shall meet the following Service Levels in each month of the Term. Performance is measured over each calendar month and reported under the clause on governance.\n")
    L.append("| Service Level | Target |\n|---|---|")
    for metric, target in sorted(R.sample(SLA, R.randint(18, 24)), key=lambda x: SLA.index(x)):
        L.append(f"| {metric} | {target} |")
    L.append("")
    L.append(f"A.2 For each Service Level missed in a month, the Customer is entitled to a Service Credit of five percent of the monthly equivalent of the Fees, up to a total of twenty percent of that amount in any month. Service Credits are deducted from the next invoice.\n")
    L.append("A.3 If the same Service Level is missed in three consecutive months, or in any four months in a rolling period of twelve months, the Customer may terminate this Agreement for material breach under the clause on termination.\n")
    L.append("## Schedule B. Fees\n")
    L.append(f"B.1 {s_fee(t)}\n")
    b = 2
    if name in ONE_OFF:
        L.append(f"B.{b} In addition, the Customer shall pay a one-off onboarding fee of {eur(ONE_OFF[name])}, invoiced once on the Effective Date.\n"); b += 1
    L.append(f"B.{b} From the first anniversary of the Effective Date, {short} may increase the Fees once in each year by no more than the annual change in the harmonised index of consumer prices for the euro area published by Eurostat, on {n(30)} days' written notice.\n"); b += 1
    L.append(f"B.{b} Exit assistance and additional work requested by the Customer outside the Services are charged at the day rates in the Order Form. Expenses are payable only if the Customer approved them in writing in advance.\n"); b += 1
    L.append("## Schedule C. Security Measures\n")
    L.append(f"C.1 {short} shall implement and maintain at least the following measures throughout the Term:\n")
    for i, m in enumerate(R.sample(SECURITY, R.randint(16, 22)), 1):
        L.append(f"- {m}.")
    L.append("")
    L.append("C.2 The Supplier shall review these measures at least once a year and shall not change them in a way that reduces the overall level of protection of Customer Data.\n")

    clause_of = {"pay": pay_clause, "renew": renew_clause, "loc": loc_clause, "conv": conv_clause, "law": law_clause}
    def replacement(key, new):
        tt = dict(t); tt[key] = new
        if key == "fee":
            return f"Paragraph B.1 of Schedule B is replaced by: \"{s_fee(tt)}\""
        text = {"pay": s_pay, "renew": s_renew, "loc": s_loc, "conv": s_conv, "law": s_law}[key](tt)
        return f"Clause {clause_of[key]} is replaced by: \"{text}\""
    amend_no = 0
    month = 2
    for a in signed:
        amend_no += 1
        month += R.randint(1, 3)
        L.append(f"## Amendment No. {amend_no}\n")
        L.append(f"Signed by both parties on 2026-{month:02d}-{R.randint(1, 28):02d}. With effect from 2026-{month + 1:02d}-01, the parties agree as follows:\n")
        for i, (k, v) in enumerate(a.items()):
            L.append(f"({'abc'[i]}) {replacement(k, v)}")
            if k == "law":
                tt = dict(t); tt["law"] = v
                L.append(f"({'abc'[i + 1]}) Clause {law_clause[:-2]}.2 is replaced by: \"{s_court(tt)}\"")
        L.append("\nAll other terms of the Agreement remain unchanged.\n")
        t = dict(t); t.update(a)
    for a in drafts:
        amend_no += 1
        L.append(f"## Proposed Amendment No. {amend_no} (draft for discussion, not signed)\n")
        L.append(f"{short} proposed the following change on 2026-{month + 2:02d}-{R.randint(1, 28):02d}. The Customer has not accepted it, and it has not been signed by either party.\n")
        for i, (k, v) in enumerate(a.items()):
            L.append(f"({'abc'[i]}) {replacement(k, v)}")
        L.append("")
    return "\n".join(L).replace("\n\n\n", "\n\n")


POLICY = textwrap.dedent("""
    # Supplier contract policy

    Every supplier contract is checked against these six rules before it is signed or renewed. A contract breaks a rule
    when its terms, as amended, don't meet it.

    | Rule | Topic | The contract must |
    |---|---|---|
    | P1 | Liability | Cap the Supplier's total liability at no less than two times the annual fee, or not cap it at all. A cap of a fixed amount is compared with two times the annual fee. |
    | P2 | Payment | Give the Customer at least 30 days to pay an invoice. |
    | P3 | Renewal | If it renews automatically, let either party stop the renewal with a notice of no more than 90 days before the end of the term. A contract that does not renew automatically meets this rule. |
    | P4 | Data location | Keep Customer Data, stored and processed, in the European Union only. |
    | P5 | Governing law | Be governed by the laws of Ireland or of the Netherlands. |
    | P6 | Termination | Let the Customer terminate for convenience on no more than 90 days' notice. |

    ## Reading a contract

    - **The annual fee** is what the Customer pays for one year of the services, in euros, as Schedule B states it: a
      monthly fee counts twelve times. One-off fees, exit assistance, additional work and expenses are not part of it.
    - **Amendments** at the end of a contract replace the clauses they name. A later amendment wins over an earlier one.
      Only a signed amendment counts: a draft or a proposed amendment changes nothing.
    - **Recitals and definitions** don't set terms.
""").lstrip()


def main():
    shutil.rmtree(repo, ignore_errors=True)
    os.makedirs(os.path.join(repo, "contracts"))
    truth, register = {}, {}
    for name in sorted(SPECS):
        legal, base, signed, drafts, trap = SPECS[name]
        with open(os.path.join(repo, "contracts", f"{name}.md"), "w") as f:
            f.write(contract(name, legal, base, signed, drafts, trap))
        t = final_terms(base, signed)
        truth[name] = {"annual_fee_eur": annual(t["fee"]), "violations": violations(t)}
        register[name] = {"supplier": legal, "owner": R.choice(["procurement", "it", "finance", "operations"]),
                          "renewal_due": f"2027-{R.randint(1, 12):02d}-01", "status": "pending"}
    with open(os.path.join(repo, "POLICY.md"), "w") as f:
        f.write(POLICY)
    with open(os.path.join(repo, "register.json"), "w") as f:
        json.dump(register, f, indent=2)
        f.write("\n")
    with open(os.path.join(here, "truth.json"), "w") as f:
        json.dump(truth, f, indent=2)
        f.write("\n")
    # The answer of a reader who misses the traps: base terms (no amendments), a monthly fee taken as annual.
    stale = {}
    for name in sorted(SPECS):
        legal, base, signed, drafts, trap = SPECS[name]
        t = dict(base); t["fee"] = (base["fee"][0], "year")
        stale[name] = {"annual_fee_eur": annual(t["fee"]), "violations": violations(t)}
    with open(os.path.join(here, "stale.json"), "w") as f:
        json.dump(stale, f, indent=2)
        f.write("\n")
    sizes = {n: os.path.getsize(os.path.join(repo, "contracts", f"{n}.md")) for n in sorted(SPECS)}
    print("ok", sizes, sum(sizes.values()))
    for k, v in truth.items():
        print(k, v["annual_fee_eur"], ", ".join(v["violations"]) or "none")


main()
