{% if membership.imported %}Again{% else %}New{% endif %} at {{ audience.name }}

{% if membership.imported %}
You were here before.

{% if membership.late_welcome %}That was in {{ membership.signed_up_month }}.{% endif %}

{% if membership.source_site %}

You came from {{ membership.source_site }}.

{% else %}

We do not know where you came from.

{% endif %}

{% endif %}

[Your boat](https://boats.example.com/yours?colour=blue&name={{ contact.first_name }}#deck) is **{% if membership.edition_interest %}{{ membership.edition_interest }}{% else %}not chosen{% endif %}**.

{% include "footer" %}
