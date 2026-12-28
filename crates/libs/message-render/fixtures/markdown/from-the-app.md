News from the harbour
From {{ audience.from_name }}

Hello {{ contact.first_name | default("there") }},

Thank you for following us{% if membership.from_app %}, right from the app{% endif %}.

{% if membership.intent_hiring %}You are looking for people who build boats. We start with those.

{% elif membership.intent_waitlist %}You are waiting for a boat. We start with the hall.

{% else %}We start with the weather.

{% endif %}Write to [{{ audience.from_email }}](mailto:harbour@example.com) at any time.

{% include "footer" %}
