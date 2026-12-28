Please confirm: {{ audience.name }}
One press and you are on the list.

{% if contact.first_name %}Hello {{ contact.first_name }},{% else %}Hello,{% endif %}

Somebody, hopefully you, asked for the {{ audience.name }} letters{% if membership.source_site %} on {{ membership.source_site }}{% endif %}. Was it you?

[Yes, put me on the list]({{ links.confirm }})

The link works for {{ links.confirm_valid_days }} days. If it was not you, do nothing.

---

{{ sender.legal_name }} · {{ sender.postal_address }}
