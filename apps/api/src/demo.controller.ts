import { Controller, Get, Header, Inject, NotFoundException } from '@nestjs/common';
import { DemoMode, demoRoles } from './demo.js';

@Controller('v1/demo')
export class DemoController {
  constructor(@Inject(DemoMode) private readonly demo: DemoMode) {}

  @Get()
  @Header('Cache-Control', 'no-store')
  describe() {
    if (!this.demo.enabled) throw new NotFoundException('This deployment is not a demo.');
    const roles = demoRoles.map(({ id, label, description }) => ({ id, label, description }));
    return { resetHours: this.demo.resetHours, roles };
  }
}
