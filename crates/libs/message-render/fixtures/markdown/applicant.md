Your place with {{ audience.from_name }}
What happens next.

{% if contact.first_name %}Hello {{ contact.first_name }},{% else %}Hello,{% endif %}

Thank you for asking about work with us{% if membership.role %} as {{ membership.role }}{% endif %}.

**What this is.** It is a list of people we ask first. It is *no* open place.

**What happens next.** We read every letter. When a boat needs your hands, we write to you.

**News, only if you want it.** If you would also like our news:

[Yes, send me the news]({{ links.optin_ever_newsletter }})

{% include "footer" %}
