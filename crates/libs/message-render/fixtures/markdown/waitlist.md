You are on the {{ audience.product }} list
{% if membership.imported %}You were on it before.{% else %}Thank you for joining.{% endif %}

{% if contact.first_name %}Hello {{ contact.first_name }},{% else %}Hello,{% endif %}

Thank you for waiting for {{ audience.product }}{% if membership.late_welcome %} since {{ membership.signed_up_month }}. That is a long time{% endif %}.

{{ audience.product_description }}

{% if membership.intent_waitlist %}You keep your place, and we write as soon as it is your turn.

{% endif %}Until then: [{{ audience.product_url_label }}]({{ audience.product_url }}).

Tom
{{ audience.product }} · [{{ audience.product_url_label }}]({{ audience.product_url }})

{% include "footer" %}
