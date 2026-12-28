Good to have you
The first letter from the harbour.

{% if contact.first_name %}Hello {{ contact.first_name }},{% else %}Hello,{% endif %}

You are on the list for {{ audience.name }}. We write when a boat is ready, and not before.

{% if membership.late_welcome %}You signed up{% if membership.source_site %} on {{ membership.source_site }}{% endif %} in {{ membership.signed_up_month }}, so this letter is late. We are sorry.

{% endif %}Our boats are built by four people in one hall.

{% if membership.edition_interest %}You asked about our {{ membership.edition_interest }} boats. Those come first.

{% endif %}{% if membership.intent_demo %}You also asked for a trip on the water. Answer with a day that suits you.

{% endif %}Tom
Acme Boats · [boats.example.com](https://boats.example.com)

{% include "footer" %}
